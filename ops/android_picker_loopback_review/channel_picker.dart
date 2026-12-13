// Detached review only. The test copy shares #25's checked wire helpers and
// immutable memory source; it has no default messenger or automatic startup.
part of 'android_picker.dart';

enum CancelReceipt { notSent, matched, missed, unknown }

final class _EpochLane {
  ChannelPicker? owner;
  int epoch = 0;
  int serial = 0;

  PickId issue(int binding) {
    if (binding == 0 || binding < epoch) throw SelectionFault.scope;
    if (binding != epoch) {
      epoch = binding;
      serial = 0;
    }
    if (serial == 0xffff) throw SelectionFault.failed;
    return (attachment: epoch, request: ++serial);
  }
}

final class _Attempt {
  _Attempt(this.ticket);
  final SelectionTicket ticket;
  final result = Completer<PickedFile?>();
  PickId? sent;
  Timer? deadline;
}

/// One caller per messenger/isolate. The binding+serial identifies a request,
/// not a user, a document, a proven source or a grant.
final class ChannelPicker implements CancellablePicker {
  ChannelPicker(this._port) {
    _lane = _lanes[_port] ??= _EpochLane();
    if (_lane.owner != null) throw SelectionFault.failed;
    _lane.owner = this;
  }

  static const name = 'top.wkbin.tianxuan.review/selectedText.v1';
  static const _codec = StandardMethodCodec();
  static final _lanes = Expando<_EpochLane>();
  final BinaryMessenger _port;
  late final _EpochLane _lane;
  _Attempt? _active;
  SelectionTicket? _last;
  Future<CancelReceipt> _cancel = Future.value(CancelReceipt.notSent);

  Future<CancelReceipt> get cancellation => _cancel;
  bool get busy => _active != null;

  static int _binding(ByteData wire) {
    // Reject nested objects, noncanonical lengths and trailing bytes before
    // StandardMethodCodec: only success + byte string of length five.
    if (wire.lengthInBytes != 8 ||
        wire.getUint32(0) != 0x00080501 ||
        wire.getUint32(4) == 0) {
      throw SelectionFault.scope;
    }
    final payload = _codec.decodeEnvelope(wire) as Uint8List;
    return ByteData.sublistView(payload).getUint32(1);
  }

  Future<ByteData> _send(ByteData call) async {
    try {
      final reply = await _port.send(name, call);
      if (reply != null) return reply;
    } catch (_) {
      // Do not forward provider, engine or platform error details.
    }
    throw SelectionFault.failed;
  }

  Future<CancelReceipt> _sendCancel(PickId id) async {
    try {
      final frame = await _send(
        _codec.encodeMethodCall(
          MethodCall('selectedText.cancel.v1', PickWire._ticket(id)),
        ),
      ).timeout(const Duration(seconds: 3));
      if (frame.lengthInBytes == 2 &&
          (frame.getUint16(0) == 1 || frame.getUint16(0) == 2)) {
        return _codec.decodeEnvelope(frame) == true
            ? CancelReceipt.matched
            : CancelReceipt.missed;
      }
    } catch (_) {
      // Unconfirmed cancellation never revalidates a local request.
    }
    return CancelReceipt.unknown;
  }

  void _finish(
    _Attempt op, {
    PickedFile? value,
    SelectionFault? failure,
    bool stop = false,
  }) {
    if (!identical(_active, op)) return;
    _active = null;
    op.deadline?.cancel();
    final id = op.sent;
    if (stop && id != null) _cancel = _sendCancel(id);
    if (failure != null) {
      op.result.completeError(failure);
    } else {
      op.result.complete(value);
    }
  }

  bool _current(_Attempt op) {
    if (!identical(_active, op)) return false;
    if (op.ticket.mayRead) return true;
    cancelSelection(op.ticket);
    return false;
  }

  @override
  Future<PickedFile?> choose(SelectionTicket ticket) {
    if (!identical(_lane.owner, this) ||
        busy ||
        identical(ticket, _last) ||
        !ticket.mayRead) {
      return Future.error(SelectionFault.failed);
    }
    _last?.expire();
    _last = ticket;
    _cancel = Future.value(CancelReceipt.notSent);
    final op = _active = _Attempt(ticket);
    op.deadline = Timer(const Duration(seconds: 125), () {
      if (_current(op)) _finish(op, failure: SelectionFault.failed, stop: true);
    });
    unawaited(_perform(op));
    return op.result.future;
  }

  Future<void> _perform(_Attempt op) async {
    try {
      final binding = await _send(
        _codec.encodeMethodCall(const MethodCall('selectedText.binding.v1')),
      );
      if (!_current(op)) return;
      final id = op.sent = _lane.issue(_binding(binding));
      final frame = await _send(PickWire.request(id));
      if (!_current(op)) return;
      final result = PickWire.requireReply(id, frame);
      if (result.status != PickStatus.text) {
        _finish(op, failure: result.status.fault);
        return;
      }
      // Success means #26's checks for this one memory snapshot only. The
      // original URI never crosses this boundary. No reusable access exists.
      _finish(
        op,
        value: PickedFile(
          ticket: op.ticket,
          facts: _accepted,
          declaredBytes: result.bytes.length,
          open: () async => _ReceivedBytes(result.bytes),
        ),
      );
    } on SelectionFault catch (fault) {
      if (_current(op)) _finish(op, failure: fault, stop: true);
    } catch (_) {
      if (_current(op)) _finish(op, failure: SelectionFault.failed, stop: true);
    }
  }

  @override
  void cancelSelection(SelectionTicket ticket) {
    final op = _active;
    if (op == null || !identical(ticket, op.ticket)) return;
    ticket.expire();
    _finish(op, stop: true);
  }

  void dispose() {
    if (!identical(_lane.owner, this)) return;
    final ticket = _last;
    if (ticket != null) {
      cancelSelection(ticket);
      ticket.expire();
    }
    _last = null;
    _lane.owner = null;
  }
}
