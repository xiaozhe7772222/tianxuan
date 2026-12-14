import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'chat_models.dart';
export 'chat_models.dart';

abstract interface class ChatPort {
  Future<Object?> invoke(String method, DeskMap args);
  Stream<Object?> events();
}

final class PlatformChatPort implements ChatPort {
  const PlatformChatPort();
  static const _methods = MethodChannel('top.wkbin.tianxuan.front/chat');
  static const _events = EventChannel('top.wkbin.tianxuan.front/chat-events');

  @override
  Future<Object?> invoke(String method, DeskMap args) =>
      _methods.invokeMethod<Object?>(method, args);

  @override
  Stream<Object?> events() => _events.receiveBroadcastStream(const {'v': 1});
}

/// The shell owns a single controller. Only events change visible state; a
/// command acknowledgement proves neither selection nor persistence.
final class ChatController extends ChangeNotifier {
  ChatController({ChatPort port = const PlatformChatPort()}) : _port = port;
  final ChatPort _port;
  int _epoch = 0;
  bool _closed = false;
  bool _started = false;
  StreamSubscription<Object?>? _listener;
  Timer? _connectionTimer;
  final _failed = <DeskPane>{};
  DeskSelection<SessionItem>? _sessions;
  Transcript? _transcript;
  DocumentIndex? _library;
  WorkflowIndex? _workflows;

  DeskSelection<SessionItem>? get sessions => _sessions;
  Transcript? get transcript => _transcript;
  DocumentIndex? get library => _library;
  WorkflowIndex? get workflows => _workflows;
  bool failed(DeskPane pane) => _failed.contains(pane);

  Future<void> start() async {
    if (_closed || _started) return;
    _started = true;
    await _connect();
  }

  Future<void> retry() async {
    if (_closed) return;
    _started = true;
    await _connect();
  }

  bool _current(int epoch) => !_closed && epoch == _epoch;

  Future<void> _connect() async {
    final epoch = ++_epoch;
    _connectionTimer?.cancel();
    final previous = _listener;
    _listener = null;
    _clear();
    notifyListeners();
    try {
      await previous?.cancel();
      if (!_current(epoch)) return;
      final reply = await _call('probe', const {}, 'ready');
      if (!_current(epoch)) return;
      if (reply == null) return _disconnect(epoch);
      _connectionTimer = Timer(
        const Duration(seconds: 10),
        () => _disconnect(epoch),
      );
      _listener = _port.events().listen(
        (event) {
          if (!_current(epoch)) return;
          _connectionTimer?.cancel();
          try {
            _apply(event as DeskMap);
          } catch (_) {
            _disconnect(epoch);
          }
        },
        onError: (Object _) => _disconnect(epoch),
        onDone: () => _disconnect(epoch),
      );
    } catch (_) {
      _disconnect(epoch);
    }
  }

  void _clear() {
    _failed.clear();
    _sessions = null;
    _transcript = null;
    _library = null;
    _workflows = null;
  }

  void _disconnect(int epoch) {
    if (!_current(epoch)) return;
    _epoch++;
    _connectionTimer?.cancel();
    _clear();
    _failed.addAll(DeskPane.values);
    notifyListeners();
  }

  void _apply(DeskMap data) {
    if (data['v'] != 1) throw const FormatException();
    switch (data['kind']) {
      case 'reset':
        _clear();
      case 'unavailable':
        final pane = DeskPane.values.byName(data.string('pane'));
        switch (pane) {
          case DeskPane.sessions:
            _sessions = null;
            _transcript = null;
          case DeskPane.transcript:
            if (data['owner'] != _sessions?.selected?.id) return;
            _transcript = null;
          case DeskPane.documents:
            _library = null;
          case DeskPane.workflows:
            _workflows = null;
        }
        _failed.add(pane);
      case 'sessions':
        final index = DeskSelection.read(data, SessionItem.read, 120);
        if (_sessions?.selected?.id != index.selected?.id) {
          _transcript = null;
          _failed.remove(DeskPane.transcript);
        }
        _sessions = index;
        _failed.remove(DeskPane.sessions);
      case 'transcript':
        final owner = _sessions?.selected?.id;
        if (owner == null || data['owner'] != owner) return;
        _transcript = Transcript.read(data);
        _failed.remove(DeskPane.transcript);
      case 'documents':
        _library = DocumentIndex.read(data);
        _failed.remove(DeskPane.documents);
      case 'workflows':
        _workflows = WorkflowIndex.read(data);
        _failed.remove(DeskPane.workflows);
      default:
        throw const FormatException();
    }
    notifyListeners();
  }

  Future<DeskMap?> _call(String name, DeskMap args, String expected) async {
    if (_closed) return null;
    final epoch = _epoch;
    try {
      final reply = await _port
          .invoke(name, {'v': 1, ...args})
          .timeout(const Duration(seconds: 12));
      if (_current(epoch) &&
          reply is DeskMap &&
          reply['v'] == 1 &&
          reply['kind'] == expected) {
        return reply;
      }
    } catch (_) {
      // Platform errors may contain raw provider details. Do not log or render them.
    }
    return null;
  }

  Future<bool> watchSession(String id) async {
    if (_sessions?.items.any((item) => item.id == id) != true) return false;
    return await _call('watchSession', {'id': id}, 'accepted') != null;
  }

  Future<bool> watchWorkflow(String id) async {
    if (_workflows?.catalog.items.any((item) => item.id == id) != true)
      return false;
    return await _call('watchWorkflow', {'id': id}, 'accepted') != null;
  }

  Future<bool> renameSession(SessionItem session, String title) async {
    final row = _sessions?.selected;
    final clean = title.trim();
    if (row == null ||
        row.id != session.id ||
        row.updated != session.updated ||
        clean.isEmpty ||
        clean.length > 80 ||
        RegExp(r'[\x00-\x1f\x7f-\x9f]').hasMatch(clean)) {
      return false;
    }
    return await _call('renameSession', {
          'id': session.id,
          'updated': session.updated,
          'title': clean,
        }, 'accepted') !=
        null;
  }

  Future<List<Excerpt>?> searchLocal(String text, {String? documentId}) async {
    final query = text.trim();
    final current = _library;
    if (current == null ||
        query.isEmpty ||
        query.length > 4000 ||
        query.contains('@kb:') ||
        (documentId != null &&
            !current.items.any((item) => item.id == documentId))) {
      return null;
    }
    final reply = await _call('searchLocal', {
      'id': documentId,
      'query': query,
      'revision': current.revision,
    }, 'matches');
    if (current != _library ||
        reply == null ||
        reply['revision'] != current.revision)
      return null;
    try {
      return reply.itemsOf(Excerpt.read, 5);
    } catch (_) {
      return null;
    }
  }

  @override
  void dispose() {
    _closed = true;
    _epoch++;
    _connectionTimer?.cancel();
    unawaited(_listener?.cancel());
    _clear();
    super.dispose();
  }
}
