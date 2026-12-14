import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'workspace_state.dart';
export 'workspace_state.dart';

/// The workbench owns one instance. Remounting a pane must not start a second
/// subscription, lose its pending draft, or invalidate a sibling's handle.
class WorkspaceController extends ChangeNotifier {
  static const _channel = 'top.wkbin.tianxuan.front/workspace';
  static const _methods = MethodChannel(_channel);
  static const _events = EventChannel('$_channel-events');

  StreamSubscription<dynamic>? _stream;
  Timer? _deadline;
  bool _closed = false;
  int _generation = 0;
  bool _requesting = false;
  WorkspaceState _state = WorkspaceState.loading;
  WorkspaceState get state => _state;

  // An in-memory draft never implicitly writes back. It cannot migrate to another handle.
  ({String previewId, String name, String text})? _draft;
  bool get dirty => _draft != null && _draft!.previewId == state.preview?.id;
  String? get draftText => dirty ? _draft?.text : null;
  String? get recoveredText => dirty ? null : _draft?.text;
  String? get recoveredName => dirty ? null : _draft?.name;

  void start() {
    if (_closed || _stream != null) return;
    final generation = ++_generation;
    _deadline = Timer(const Duration(seconds: 20), () {
      if (_current(generation) && state.session.isEmpty) {
        _publish(
          WorkspaceState.loading.status(busy: false, errorCode: 'INACTIVE'),
        );
      }
    });
    _stream = _events
        .receiveBroadcastStream(const {'v': 1})
        .listen(
          (Object? event) {
            if (!_current(generation)) return;
            try {
              final next = WorkspaceState.decode(event);
              if (!_accept(next)) return;
              _deadline?.cancel();
              _publish(
                next.status(busy: _requesting, errorCode: next.errorCode),
              );
            } catch (_) {
              _broken(generation);
            }
          },
          onError: (Object _) => _broken(generation),
          onDone: () => _broken(generation),
        );
  }

  void _broken(int generation) {
    if (!_current(generation)) return;
    _deadline?.cancel();
    _generation++;
    _requesting = false;
    _publish(
      WorkspaceState.loading.status(busy: false, errorCode: 'UNAVAILABLE'),
    );
  }

  bool _current(int generation) => !_closed && generation == _generation;
  bool _accept(WorkspaceState next) =>
      (state.session.isEmpty || next.session == state.session) &&
      next.revision > state.revision;

  void _publish(WorkspaceState next) {
    if (_closed) return;
    _state = next;
    notifyListeners();
  }

  void updateDraft(String previewId, String text) {
    final preview = state.preview;
    if (_closed ||
        preview == null ||
        preview.id != previewId ||
        recoveredText != null)
      return;
    final wasDirty = dirty;
    _draft = text == preview.text
        ? null
        : (previewId: previewId, name: preview.name, text: text);
    if (wasDirty != dirty) notifyListeners();
  }

  void discardRecovery() {
    if (_closed || recoveredText == null) return;
    _draft = null;
    notifyListeners();
  }

  Future<bool> select(String id) => _run('select', {'projectId': id});
  Future<bool> open(String id) => _run('open', {'entryId': id});
  Future<bool> next() => _run('next');
  Future<bool> previous() => _run('previous');

  Future<bool> back({bool discardDraft = false}) async {
    if (dirty && !discardDraft) return false;
    final prior = _draft;
    final ok = await _run('back');
    if (ok && !_closed && discardDraft && _draft == prior && prior != null) {
      _draft = null;
      notifyListeners();
    }
    return ok;
  }

  Future<bool> save(String previewId, String text) async {
    if (_closed ||
        state.busy ||
        state.preview?.id != previewId ||
        recoveredText != null) {
      return false;
    }
    updateDraft(previewId, text);
    if (text.length > 4 * 1024 * 1024) {
      _publish(state.status(busy: false, errorCode: 'LIMIT'));
      return false;
    }
    return _run('save', {'previewId': previewId, 'text': text});
  }

  Future<bool> refresh() async {
    if (_closed || _requesting) return false;
    if (state.session.isNotEmpty) return _run('refresh');
    final generation = ++_generation;
    _deadline?.cancel();
    _publish(WorkspaceState.loading);
    // EventChannel unregisters synchronously. Its broadcast cancel Future is
    // not a native ACK; cancel and listen use the same ordered channel.
    unawaited(_stream?.cancel());
    if (!_current(generation)) return false;
    _stream = null;
    start();
    return true;
  }

  Future<bool> _run(
    String method, [
    Map<String, Object> fields = const {},
  ]) async {
    if (_closed || _requesting || state.busy || state.session.isEmpty)
      return false;
    if (recoveredText != null && method != 'refresh') return false;
    final generation = _generation;
    final before = state;
    _requesting = true;
    _publish(before.status(busy: true));
    try {
      final raw = await _methods.invokeMethod<Object?>(method, {
        'v': 1,
        'session': before.session,
        'revision': before.revision,
        ...fields,
      });
      if (!_current(generation)) return false;
      final next = WorkspaceState.decode(raw);
      if (next.session != before.session || next.revision <= before.revision) {
        throw const FormatException();
      }
      final ok = next.errorCode == null;
      if (method == 'save' && ok) {
        if (next.preview == null ||
            next.preview!.text != fields['text'] ||
            next.preview!.id == fields['previewId']) {
          throw const FormatException();
        }
        if (_draft?.previewId == fields['previewId'] &&
            _draft?.text == fields['text']) {
          _draft = null;
        }
      }
      if (_accept(next)) _state = next;
      return ok;
    } catch (_) {
      if (_current(generation)) {
        _state = state.status(
          busy: false,
          errorCode: method == 'save' ? 'INTERRUPTED' : 'INACTIVE',
        );
      }
      return false;
    } finally {
      if (_current(generation)) {
        _requesting = false;
        _publish(state.status(busy: false, errorCode: state.errorCode));
      }
    }
  }

  @override
  void dispose() {
    _closed = true;
    _generation++;
    _deadline?.cancel();
    unawaited(_stream?.cancel());
    _stream = null;
    _draft = null;
    _state = WorkspaceState.loading;
    super.dispose();
  }
}
