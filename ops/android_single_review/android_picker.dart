// Synthetic Android boundary ONLY. No platform channel, OS picker, path,
// ContentResolver, persistence, model or process is used by this review.
import 'dart:async';
import 'dart:convert';
import 'dart:typed_data' show Endian;

import 'package:flutter/services.dart';

import 'single_file.dart';

/// Immutable plan. Outgoing flags grant nothing to the destination.
final class PickerPlan {
  const PickerPlan._(this.id);
  final PickId id;
  String get action => 'android.intent.action.GET_CONTENT';
  String get category => 'android.intent.category.OPENABLE';
  String get mime => 'text/*';
  int get flags => 0;
  Map<String, bool> get extras => const {
    'android.intent.extra.LOCAL_ONLY': true,
    'android.intent.extra.ALLOW_MULTIPLE': false,
  };
}

typedef PickId = ({int attachment, int request});

// The status numbers, not enum indices, are part of this test protocol.
enum PickStatus {
  text(0, null),
  cancelled(1, null),
  scope(2, SelectionFault.scope),
  limit(3, SelectionFault.limit),
  nonText(4, SelectionFault.nonText),
  changed(5, SelectionFault.changed),
  failed(6, SelectionFault.failed);

  const PickStatus(this.code, this.fault);
  final int code;
  final SelectionFault? fault;
}

typedef PickReply = ({PickStatus status, Uint8List bytes});

/// One method, one byte-string type, explicit identity. This is not an
/// authentication protocol. A trusted host must own the activity and result.
abstract final class PickWire {
  static const _codec = StandardMethodCodec();
  static const _method = 'selectedText.read.v1';
  static const _payloadHeader = 8;

  static Uint8List _ticket(PickId id) {
    if (id.attachment < 1 ||
        id.attachment > 0xffffffff ||
        id.request < 1 ||
        id.request > 0xffff) {
      throw SelectionFault.scope;
    }
    return (ByteData(7)
          ..setUint8(0, 1)
          ..setUint32(1, id.attachment)
          ..setUint16(5, id.request))
        .buffer
        .asUint8List();
  }

  static ByteData request(PickId id) =>
      _codec.encodeMethodCall(MethodCall(_method, _ticket(id)));

  static void requireRequest(PickId expected, ByteData call) {
    final canonical = request(expected);
    if (call.lengthInBytes != canonical.lengthInBytes)
      throw SelectionFault.scope;
    for (var i = 0; i < call.lengthInBytes; i++) {
      if (call.getUint8(i) != canonical.getUint8(i)) throw SelectionFault.scope;
    }
    final decoded = _codec.decodeMethodCall(call);
    if (decoded.method != _method || decoded.arguments is! Uint8List) {
      throw SelectionFault.scope;
    }
  }

  static void _validate(PickStatus status, Uint8List data) {
    if (data.length > singleFileLimit) throw SelectionFault.limit;
    if (status != PickStatus.text) {
      if (data.isNotEmpty) throw SelectionFault.scope;
      return;
    }
    try {
      if (utf8.decode(data, allowMalformed: false).contains('\u0000')) {
        throw SelectionFault.nonText;
      }
    } on FormatException {
      throw SelectionFault.nonText;
    }
  }

  static ByteData reply(PickId id, PickStatus status, [Uint8List? body]) {
    final bytes = body ?? Uint8List(0);
    _validate(status, bytes);
    final payload = Uint8List(_payloadHeader + bytes.length)
      ..setAll(0, _ticket(id))
      ..[7] = status.code
      ..setAll(_payloadHeader, bytes);
    return _codec.encodeSuccessEnvelope(payload);
  }

  static PickReply requireReply(PickId expected, ByteData wire) {
    // Check exact type, canonical length and end before the generic decoder.
    // StandardMethodCodec itself does not require EOF on a success envelope.
    final length = wire.lengthInBytes;
    if (length < _payloadHeader + 3 ||
        length > singleFileLimit + _payloadHeader + 7 ||
        wire.getUint8(0) != 0 ||
        wire.getUint8(1) != 8) {
      throw SelectionFault.scope;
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
        count < _payloadHeader ||
        count > singleFileLimit + _payloadHeader) {
      throw SelectionFault.scope;
    }
    final payload = _codec.decodeEnvelope(wire) as Uint8List;
    final ticket = _ticket(expected);
    for (var i = 0; i < ticket.length; i++) {
      if (payload[i] != ticket[i]) throw SelectionFault.scope;
    }
    final status = PickStatus.values.firstWhere(
      (s) => s.code == payload[7],
      orElse: () => throw SelectionFault.scope,
    );
    final bytes = Uint8List.fromList(
      Uint8List.sublistView(payload, _payloadHeader),
    );
    _validate(status, bytes);
    return (status: status, bytes: bytes);
  }
}

/// A local test double for the fields a native adapter would have to check.
/// The URI stays here, not in PickWire, the workspace or a diagnostic.
final class SyntheticResult {
  SyntheticResult({
    required this.data,
    required this.returnedFlags,
    required this.hasClipData,
    required this.hasExtraStream,
    required this.isDocument,
    required this.isTree,
    required this.openable,
    required this.localSourceConfirmed,
    required this.mime,
    required this.open,
    this.declaredBytes,
  });
  final Uri? data;
  final int? returnedFlags;
  final bool? hasClipData;
  final bool? hasExtraStream;
  final bool? isDocument;
  final bool? isTree;
  final bool? openable;
  final bool? localSourceConfirmed;
  final String? mime;
  final int? declaredBytes;
  final Future<SelectedInput> Function() open;

  bool get acceptable {
    final uri = data;
    final type = mime;
    // Conservative subset, not a replacement for Android's URI APIs.
    if (uri == null ||
        uri.scheme != 'content' ||
        !uri.hasAuthority ||
        uri.userInfo.isNotEmpty ||
        uri.hasPort ||
        uri.hasQuery ||
        uri.hasFragment ||
        !RegExp(r'^[a-zA-Z0-9][a-zA-Z0-9_.-]*$').hasMatch(uri.authority) ||
        uri.pathSegments.length != 2 ||
        uri.pathSegments.first != 'document' ||
        {'', '.', '..'}.contains(uri.pathSegments.last))
      return false;
    // Exactly a read flag. Refuse write (2), persistable (64), prefix (128),
    // unknown bits and absent flags, even if a provider might be usable.
    return returnedFlags == 1 &&
        hasClipData == false &&
        hasExtraStream == false &&
        isDocument == true &&
        isTree == false &&
        openable == true &&
        localSourceConfirmed == true &&
        type != null &&
        RegExp(r'^text/[A-Za-z0-9][A-Za-z0-9.+_-]*$').hasMatch(type);
  }
}

// Used only after checking the correlated result or a successful checked frame.
const _accepted = SelectionFacts(
  uriCount: 1,
  scheme: 'content',
  hasAuthority: true,
  openable: true,
  directory: false,
  tree: false,
  hasClipData: false,
  transientRead: true,
  writeRequested: false,
  persistenceRequested: false,
);

final class _CheckedSource implements SingleFilePicker {
  const _CheckedSource(this.source);
  final SyntheticResult source;
  @override
  Future<PickedFile?> choose(SelectionTicket ticket) async => PickedFile(
    ticket: ticket,
    facts: _accepted,
    declaredBytes: source.declaredBytes,
    open: source.open,
  );
}

final class _ReceivedBytes implements SelectedInput {
  _ReceivedBytes(this.bytes);
  final Uint8List bytes;
  int _offset = 0;
  bool _closed = false;
  @override
  Future<Uint8List?> next(int maxBytes) async {
    if (_closed) throw SelectionFault.failed;
    if (_offset == bytes.length) return null;
    final start = _offset;
    _offset += (bytes.length - start).clamp(1, maxBytes);
    return Uint8List.sublistView(bytes, start, _offset);
  }

  @override
  Future<void> close() async {
    _closed = true;
  }
}

final class ActivityAttachment {
  ActivityAttachment._(this._epoch);
  final int _epoch;
}

final class _Pending {
  _Pending(this.owner, this.ticket, this.plan);
  final ActivityAttachment owner;
  final SelectionTicket ticket;
  final PickerPlan plan;
  final source = SelectionRound();
  final completion = Completer<ByteData?>();
  bool claimed = false;
}

/// Test-only, in-process model. Attaching does not prompt. Neither the request
/// nor IDs can launch on their own: the only entry is the review's picker.
final class AndroidPickerReview implements CancellablePicker {
  ActivityAttachment? _attached;
  SelectionTicket? _lastTicket;
  int _epoch = 0;
  int _sequence = 0;
  _Pending? _pending;
  PickerPlan? get pending => _pending?.plan;

  ActivityAttachment attach() {
    final previous = _attached;
    if (previous != null) detach(previous);
    if (_epoch >= 0xffffffff) throw SelectionFault.failed;
    return _attached = ActivityAttachment._(++_epoch);
  }

  void detach(ActivityAttachment owner) {
    if (!identical(_attached, owner)) return;
    _attached = null;
    final ticket = _lastTicket;
    if (ticket != null) cancelSelection(ticket);
    _lastTicket = null;
  }

  @override
  void cancelSelection(SelectionTicket ticket) {
    if (!identical(ticket, _lastTicket)) return;
    ticket.expire();
    final request = _pending;
    if (request == null || !identical(request.ticket, ticket)) return;
    _pending = null;
    request.source.cancel();
    if (!request.completion.isCompleted) request.completion.complete(null);
  }

  // Check the original workbench too: it may be disposed without a rebuild
  // or notification, even though the synthetic activity is still attached.
  bool _live(_Pending request) {
    if (!identical(_pending, request) || !identical(_attached, request.owner))
      return false;
    if (request.ticket.mayRead) return true;
    cancelSelection(request.ticket);
    return false;
  }

  @override
  Future<PickedFile?> choose(SelectionTicket ticket) async {
    final owner = _attached;
    if (owner == null ||
        _pending != null ||
        !ticket.mayRead ||
        identical(_lastTicket, ticket) ||
        _sequence >= 0xffff) {
      throw SelectionFault.failed;
    }
    _lastTicket?.expire();
    _lastTicket = ticket;
    // Never recycle a request code during this model's lifetime.
    final id = (attachment: owner._epoch, request: ++_sequence);
    PickWire.requireRequest(id, PickWire.request(id));
    final operation = _pending = _Pending(owner, ticket, PickerPlan._(id));
    try {
      final frame = await operation.completion.future;
      if (frame == null || !_live(operation)) return null;
      final result = PickWire.requireReply(id, frame);
      if (result.status == PickStatus.cancelled) return null;
      final failure = result.status.fault;
      if (failure != null) throw failure;
      return PickedFile(
        ticket: ticket,
        facts: _accepted,
        declaredBytes: result.bytes.length,
        open: () async => _ReceivedBytes(result.bytes),
      );
    } finally {
      if (identical(_pending, operation)) _pending = null;
    }
  }

  /// Wrong activity/code or a duplicate cannot consume a newer pending result.
  bool onResult(
    ActivityAttachment owner,
    int requestCode,
    int resultCode,
    SyntheticResult? data,
  ) {
    final operation = _pending;
    if (operation == null ||
        operation.claimed ||
        !identical(operation.owner, owner) ||
        operation.plan.id.request != requestCode ||
        !_live(operation)) {
      return false;
    }
    operation.claimed = true;
    if (resultCode == 0) {
      _finish(operation, PickStatus.cancelled);
    } else if (resultCode != -1 || data == null) {
      _finish(operation, PickStatus.scope);
    } else {
      unawaited(_read(operation, data));
    }
    return true;
  }

  Future<void> _read(_Pending operation, SyntheticResult result) async {
    try {
      if (!result.acceptable) throw SelectionFault.scope;
      // Reuse #24's bounded reader rather than adding a second I/O policy.
      // No provider bytes are put on the wire before close and validation.
      final snapshot = await operation.source.receive(
        _CheckedSource(result),
        current: () => _live(operation),
      );
      if (snapshot == null || !_live(operation)) return;
      final document = await snapshot.open(
        SingleFileSnapshot.project,
        SingleFileSnapshot.name,
      );
      if (!_live(operation)) return;
      _finish(operation, PickStatus.text, utf8.encode(document.text));
    } on SelectionFault catch (fault) {
      _finish(
        operation,
        PickStatus.values.singleWhere((s) => s.fault == fault),
      );
    } catch (_) {
      _finish(operation, PickStatus.failed);
    }
  }

  void _finish(_Pending operation, PickStatus status, [Uint8List? body]) {
    if (!_live(operation) || operation.completion.isCompleted) return;
    operation.completion.complete(
      PickWire.reply(operation.plan.id, status, body),
    );
  }
}
