part of '../preview_text_action.dart';

// A native host must independently enforce a single, local, transient read.
// This protocol has no filename, URI, workspace port or authority field.
enum _Fault {
  scope('请选择一个可临时读取的文本文件。'),
  limit('所选文件超过 4 MiB。'),
  nonText('所选文件不是有效的 UTF-8 文本。'),
  changed('文件长度不一致，请重新选择。'),
  failed('无法读取所选文件，请重试。'),
  bindingChanged.blocked(PreviewTextAvailability.changing),
  missingPlugin.blocked(PreviewTextAvailability.missingPlugin),
  unavailable.blocked(PreviewTextAvailability.unavailable);

  const _Fault(this.label) : block = null;
  const _Fault.blocked(this.block) : label = '';
  final PreviewTextAvailability? block;
  final String label;
}

typedef _Id = ({int attachment, int request});
typedef _Snapshot = ({_Id id, String text});

abstract final class _Wire {
  static const codec = StandardMethodCodec();
  static const _limit = 4 * 1024 * 1024;
  static const _header = 8;

  static Uint8List ticket(_Id id) {
    if (id.attachment < 1 ||
        id.attachment > 0xffffffff ||
        id.request < 1 ||
        id.request > 0xffff) {
      throw _Fault.scope;
    }
    return (ByteData(7)
          ..setUint8(0, 1)
          ..setUint32(1, id.attachment)
          ..setUint16(5, id.request))
        .buffer
        .asUint8List();
  }

  static int binding(ByteData wire) {
    if (wire.lengthInBytes != 8 ||
        wire.getUint32(0) != 0x00080501 ||
        wire.getUint32(4) == 0) {
      throw _Fault.unavailable;
    }
    final payload = codec.decodeEnvelope(wire) as Uint8List;
    return ByteData.sublistView(payload).getUint32(1);
  }

  static ({_Snapshot? value, _Fault? failure}) reply(_Id id, ByteData wire) {
    // StandardMethodCodec itself does not require EOF on a success envelope.
    // Reject all but one canonical, bounded byte string before decoding it.
    final length = wire.lengthInBytes;
    if (length < _header + 3 ||
        length > _limit + _header + 7 ||
        wire.getUint8(0) != 0 ||
        wire.getUint8(1) != 8) {
      throw _Fault.scope;
    }
    final tag = wire.getUint8(2);
    final count = switch (tag) {
      254 => wire.getUint16(3, Endian.host),
      255 => wire.getUint32(3, Endian.host),
      _ => tag,
    };
    final prefix = tag == 255
        ? 7
        : tag == 254
        ? 5
        : 3;
    if ((tag == 254 && count < 254) ||
        (tag == 255 && count <= 0xffff) ||
        count != length - prefix ||
        count < _header ||
        count > _limit + _header) {
      throw _Fault.scope;
    }
    final bytes = codec.decodeEnvelope(wire) as Uint8List;
    final expected = ticket(id);
    for (var i = 0; i < expected.length; i++) {
      if (bytes[i] != expected[i]) throw _Fault.scope;
    }
    final status = bytes[7];
    if (status != 0) {
      if (count != _header) throw _Fault.scope;
      // A valid terminal status is not a malformed frame. Do not send
      // another cancellation to an operation the host has already closed.
      final failure = switch (status) {
        1 => null,
        2 => _Fault.scope,
        3 => _Fault.limit,
        4 => _Fault.nonText,
        5 => _Fault.changed,
        6 => _Fault.failed,
        _ => throw _Fault.scope,
      };
      return (value: null, failure: failure);
    }
    // No second stream or temporary file: validate and consume synchronously.
    // Dart's decoder removes one leading BOM; restore it exactly once.
    final body = Uint8List.sublistView(bytes, _header);
    final bom =
        body.length >= 3 &&
        body[0] == 0xef &&
        body[1] == 0xbb &&
        body[2] == 0xbf;
    try {
      final decoded = utf8.decode(body, allowMalformed: false);
      if (decoded.contains('\u0000')) throw _Fault.nonText;
      return (
        value: (id: id, text: bom ? '\uFEFF$decoded' : decoded),
        failure: null,
      );
    } on FormatException {
      throw _Fault.nonText;
    }
  }
}

final class _Lane {
  _TextChannel? owner;
  int epoch = 0;
  int serial = 0;
  bool retired = false;

  void observe(int binding) {
    if (binding < epoch || binding == 0) throw _Fault.scope;
    if (binding > epoch) {
      epoch = binding;
      serial = 0;
      retired = false;
    }
  }

  _Id issue(int binding) {
    observe(binding);
    if (serial == 0xffff) throw _Fault.failed;
    return (attachment: epoch, request: ++serial);
  }
}

final class _Attempt {
  _Attempt(this.current);
  bool Function()? current;
  final result = Completer<_Snapshot?>();
  _Id? sent;
  Timer? deadline;
}

/// One caller per messenger/isolate. Dropping the caller does not reset its
/// high-water marks. Neither a binding nor a successful read proves a grant.
final class _TextChannel {
  _TextChannel(this._port, this._expected) {
    _lane = _lanes[_port] ??= _Lane();
    if (_lane.epoch != _expected || _lane.retired) throw _Fault.bindingChanged;
    if (_lane.owner != null) throw _Fault.failed;
    _lane.owner = this;
  }

  static const _name = 'top.wkbin.tianxuan.review/selectedText.v1';
  static const _binding = MethodCall('selectedText.binding.v1');
  static const _short = Duration(seconds: 3);
  static final _lanes = Expando<_Lane>();
  // No platform calls: correlate only the host's existing lifecycle facts.
  static bool acceptAttachment(BinaryMessenger port, int epoch) {
    final lane = _lanes[port] ??= _Lane();
    if (lane.owner != null ||
        epoch < lane.epoch ||
        (lane.retired && epoch == lane.epoch)) {
      return false;
    }
    lane.observe(epoch);
    return true;
  }

  static void retireAttachment(BinaryMessenger port, int epoch) {
    final lane = _lanes[port];
    if (lane != null && lane.epoch == epoch) lane.retired = true;
  }

  final int _expected;
  final BinaryMessenger _port;
  late final _Lane _lane;
  _Attempt? _active;
  bool get awaitingRead => _active?.sent != null;

  Future<ByteData> _send(MethodCall method) async {
    try {
      final reply = await _port.send(
        _name,
        _Wire.codec.encodeMethodCall(method),
      );
      if (reply != null) return reply;
    } on MissingPluginException {
      throw _Fault.missingPlugin;
    } catch (_) {
      // Never expose provider or engine error details.
    }
    // A null reply alone does not establish that a plugin is missing.
    throw _Fault.unavailable;
  }

  Future<bool?> _stop(_Id id) async {
    try {
      final ack = await _send(
        MethodCall('selectedText.cancel.v1', _Wire.ticket(id)),
      ).timeout(_short);
      if (ack.lengthInBytes != 2 ||
          (ack.getUint16(0) != 1 && ack.getUint16(0) != 2)) {
        return null;
      }
      return _Wire.codec.decodeEnvelope(ack) as bool;
    } catch (_) {
      // A missing or malformed acknowledgement cannot revive a retired read.
      return null;
    }
  }

  void _finish(
    _Attempt op, {
    _Snapshot? value,
    _Fault? failure,
    bool stop = false,
  }) {
    if (!identical(_active, op)) return;
    _active = null;
    op.current = null;
    op.deadline?.cancel();
    final id = op.sent;
    if (stop && id != null) unawaited(_stop(id));
    if (failure != null) {
      op.result.completeError(failure);
    } else {
      op.result.complete(value);
    }
  }

  Future<_Snapshot?> read(bool Function() current) {
    if (!identical(_lane.owner, this) || _active != null || !current()) {
      throw _Fault.failed;
    }
    final op = _active = _Attempt(current);
    op.deadline = Timer(const Duration(seconds: 125), () {
      _finish(op, failure: _Fault.failed, stop: true);
    });
    unawaited(_perform(op));
    return op.result.future;
  }

  Future<void> _perform(_Attempt op) async {
    bool live() {
      if (!identical(_active, op)) return false;
      if (op.current?.call() == true) return true;
      _finish(op, stop: true);
      return false;
    }

    try {
      final binding = await _send(_binding);
      if (!live()) return;
      final observed = _Wire.binding(binding);
      if (observed > _lane.epoch) _lane.observe(observed);
      if (observed != _expected || _lane.epoch != _expected || _lane.retired) {
        throw _Fault.bindingChanged;
      }
      final id = op.sent = _lane.issue(observed);
      final frame = await _send(
        MethodCall('selectedText.read.v1', _Wire.ticket(id)),
      );
      if (!live()) return;
      final reply = _Wire.reply(id, frame);
      _finish(op, value: reply.value, failure: reply.failure);
    } catch (error) {
      _finish(
        op,
        failure: error is _Fault ? error : _Fault.failed,
        stop: error != _Fault.missingPlugin,
      );
    }
  }

  Future<bool> sameBinding(_Id id, bool Function() current) async {
    bool owns() =>
        identical(_lane.owner, this) &&
        _active == null &&
        _lane.epoch == id.attachment &&
        _lane.serial == id.request &&
        current();
    if (!owns()) return false;
    final frame = await _send(_binding)
        .timeout(_short, onTimeout: () => throw _Fault.unavailable);
    if (!owns()) return false;
    // A fresh higher epoch retires the old one; a cancelled reply cannot.
    final observed = _Wire.binding(frame);
    if (observed > _lane.epoch) _lane.observe(observed);
    return !_lane.retired && observed == id.attachment;
  }

  void cancel() {
    final op = _active;
    if (op != null) _finish(op, stop: true);
  }

  void dispose() {
    if (!identical(_lane.owner, this)) return;
    cancel();
    _lane.owner = null;
  }
}
