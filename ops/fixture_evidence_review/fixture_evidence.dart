// Review-only adapter for the 0.1.3 temporary fixture. No host or UI wiring.
import 'dart:async';

import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';
import 'package:tianxuan_rewrite/fixture_workspace.dart';

/// Identity only. Never use the shared project name as a binding.
final class FixtureBinding {
  FixtureBinding._();

  bool _active = true;
  bool get active => _active;
}

/// Starts and nonpositive outcomes are not read/write capability claims.
enum FixtureSignalKind {
  openStarted,
  documentOpened,
  openNotEstablished,
  saveStarted,
  changedTextCommitted,
  sameTextReplaced,
  commitNotEstablished,
  observationStopped,
}

/// An opaque attempt ties exactly one outer operation to its completion.
/// No path, document, text, file handle, exception or permission leaves here.
final class FixtureSignal {
  FixtureSignal._(this.binding, this.attempt, this.kind);

  final FixtureBinding binding;
  final Object? attempt;
  final FixtureSignalKind kind;
}

typedef FixtureListener = FutureOr<void> Function(FixtureSignal signal);

/// Wrap one already-created concrete fixture, not an arbitrary file provider.
/// The trusted owner retains one instance for the lifetime of its controller.
/// Its observer only consumes events; it must not initiate file operations.
final class FixtureEvidenceFiles implements WorkspaceFiles {
  FixtureEvidenceFiles(this._fixture, FixtureListener listener)
    : _listener = listener;

  final FixtureWorkspace _fixture;
  final FixtureBinding binding = FixtureBinding._();
  FixtureListener? _listener;

  void _notify(
    FixtureListener listener,
    Object? attempt,
    FixtureSignalKind kind,
  ) {
    final signal = FixtureSignal._(binding, attempt, kind);
    // A diagnostic consumer must never change a read, turn a committed edit
    // into a failure, or replace the original exception. Do not await it.
    Future<void>.sync(() => listener(signal)).ignore();
  }

  void _event(Object attempt, FixtureSignalKind kind) {
    final listener = _listener;
    if (listener != null) _notify(listener, attempt, kind);
  }

  /// Ends observation only. It cannot cancel, authorize or revoke the file
  /// provider. The owner remains responsible for its real lifecycle.
  void stopObserving() {
    final listener = _listener;
    if (listener == null) return;
    _listener = null;
    binding._active = false;
    _notify(listener, null, FixtureSignalKind.observationStopped);
  }

  @override
  Future<DirectorySnapshot> list(String project, String directory) =>
      _fixture.list(project, directory);

  @override
  Future<WorkspaceDocument> open(String project, String relativePath) async {
    final attempt = Object();
    _event(attempt, FixtureSignalKind.openStarted);
    try {
      // The delegate checks the revision, size, UTF-8 and leading BOM first.
      final document = await _fixture.open(project, relativePath);
      _event(attempt, FixtureSignalKind.documentOpened);
      return _ObservedDocument(this, document);
    } catch (_) {
      _event(attempt, FixtureSignalKind.openNotEstablished);
      rethrow;
    }
  }

  Future<WorkspaceDocument> _save(WorkspaceDocument base, String text) async {
    final attempt = Object();
    _event(attempt, FixtureSignalKind.saveStarted);
    try {
      // The fixture itself performs its two internal reads. Calling its own
      // document handle preserves revision checks and observes no nested opens.
      final saved = await base.save(text);
      final kind = saved.text != text
          ? FixtureSignalKind.commitNotEstablished
          : base.text == text
          ? FixtureSignalKind.sameTextReplaced
          : FixtureSignalKind.changedTextCommitted;
      _event(attempt, kind);
      return _ObservedDocument(this, saved);
    } catch (_) {
      _event(attempt, FixtureSignalKind.commitNotEstablished);
      rethrow;
    }
  }
}

final class _ObservedDocument implements WorkspaceDocument {
  _ObservedDocument(this._files, this._base);
  final FixtureEvidenceFiles _files;
  final WorkspaceDocument _base;

  @override
  String get text => _base.text;

  @override
  Future<WorkspaceDocument> save(String text) => _files._save(_base, text);
}
