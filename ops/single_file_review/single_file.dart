// Detached 0.1.5 review prototype. No OS channel, real file, or write port.
import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

const singleFileLimit = 4 * 1024 * 1024;
const _chunkLimit = 64 * 1024;

/// A real host would bind each result to the gesture, never to a filename.
final class SelectionTicket {
  SelectionTicket._();
}

abstract interface class SingleFilePicker {
  Future<PickedFile?> choose(SelectionTicket ticket);
}

/// No pathname, directory traversal, persistence, save or external action.
abstract interface class SelectedInput {
  /// null = EOF. A non-null result must contain 1..maxBytes bytes.
  Future<Uint8List?> next(int maxBytes);
  Future<void> close();
}

/// Synthetic host facts, not an Android parser or authorization check.
/// Unknown facts fail closed. No data URI or provider identity reaches the IDE.
final class SelectionFacts {
  const SelectionFacts({
    required this.uriCount,
    required this.scheme,
    required this.hasAuthority,
    required this.openable,
    required this.directory,
    required this.tree,
    required this.hasClipData,
    required this.transientRead,
    required this.writeRequested,
    required this.persistenceRequested,
  });
  final int? uriCount;
  final String? scheme;
  final bool? hasAuthority;
  final bool? openable;
  final bool? directory;
  final bool? tree;
  final bool? hasClipData;
  final bool? transientRead;
  // Requested use, not all flags a provider might advertise.
  final bool? writeRequested;
  final bool? persistenceRequested;

  bool get admissible =>
      uriCount == 1 &&
      scheme == 'content' &&
      hasAuthority == true &&
      openable == true &&
      directory == false &&
      tree == false &&
      hasClipData == false &&
      transientRead == true &&
      writeRequested == false &&
      persistenceRequested == false;
}

final class PickedFile {
  PickedFile({
    required this.ticket,
    required this.facts,
    required this.open,
    this.declaredBytes,
  });

  final SelectionTicket ticket;
  final SelectionFacts facts;
  final int? declaredBytes;
  final Future<SelectedInput> Function() open;
}

enum SelectionFault {
  scope('请选择一个可临时读取的文本文件。'),
  limit('所选文件超过 4 MiB。'),
  nonText('所选文件不是有效的 UTF-8 文本。'),
  changed('文件长度不一致，请重新选择。'),
  failed('无法读取所选文件，请重试。');

  const SelectionFault(this.label);
  final String label;
}

final class _Rejected {
  const _Rejected(this.fault);
  final SelectionFault fault;
}

/// Single-use, memory-only request. Revocation is terminal even across ABA.
final class SelectionRound {
  final _ticket = SelectionTicket._();
  bool _started = false;
  bool _cancelled = false;
  SelectedInput? _input;
  Future<void>? _closing;

  Future<void> _close() => _closing ??= Future<void>.microtask(_input!.close);

  void cancel() {
    _cancelled = true;
    // Best effort to interrupt an already-started read. Its result is stale
    // independently of whether a provider can abort the outstanding future.
    if (_input != null) unawaited(_close().catchError((Object _) {}));
  }

  Future<SingleFileSnapshot?> receive(
    SingleFilePicker picker, {
    required bool Function() current,
  }) async {
    bool live() => !_cancelled && current();
    if (_started) return null;
    _started = true;
    if (!live()) return null;
    try {
      final result = await picker.choose(_ticket);
      if (!live() || result == null) return null;
      if (!identical(result.ticket, _ticket) || !result.facts.admissible) {
        throw const _Rejected(SelectionFault.scope);
      }
      final length = result.declaredBytes;
      if (length != null) {
        if (length < 0) throw const _Rejected(SelectionFault.changed);
        if (length > singleFileLimit)
          throw const _Rejected(SelectionFault.limit);
      }

      final bytes = BytesBuilder(copy: true);
      final input = _input = await result.open();
      try {
        while (live()) {
          // One extra byte detects growth, including at exactly 4 MiB.
          final allowed = (singleFileLimit - bytes.length + 1).clamp(
            1,
            _chunkLimit,
          );
          final chunk = await input.next(allowed);
          if (!live()) return null;
          if (chunk == null) break;
          if (chunk.isEmpty || chunk.length > allowed) {
            throw const _Rejected(SelectionFault.failed);
          }
          if (chunk.length + bytes.length > singleFileLimit) {
            throw const _Rejected(SelectionFault.limit);
          }
          if (length != null && chunk.length + bytes.length > length) {
            throw const _Rejected(SelectionFault.changed);
          }
          bytes.add(chunk);
        }
      } finally {
        await _close();
      }
      if (!live()) return null;
      if (length != null && length != bytes.length) {
        throw const _Rejected(SelectionFault.changed);
      }
      final data = bytes.takeBytes();
      final bom =
          data.length >= 3 &&
          data[0] == 0xef &&
          data[1] == 0xbb &&
          data[2] == 0xbf;
      final String decoded;
      try {
        decoded = utf8.decode(data, allowMalformed: false);
      } on FormatException {
        throw const _Rejected(SelectionFault.nonText);
      }
      if (decoded.contains('\u0000')) {
        throw const _Rejected(SelectionFault.nonText);
      }
      return SingleFileSnapshot._(bom ? '\uFEFF$decoded' : decoded);
    } on _Rejected catch (error) {
      if (!live()) return null;
      throw error.fault;
    } catch (_) {
      if (!live()) return null;
      // Provider messages and identifiers are never surfaced.
      throw SelectionFault.failed;
    } finally {
      _input = null;
    }
  }
}

/// Exactly one alias from an immutable snapshot; no reopening the provider.
final class SingleFileSnapshot implements WorkspaceFiles {
  SingleFileSnapshot._(String text)
    : _document = ReadOnlyWorkspaceDocument(text);

  static const project = '单文件 · 只读';
  static const name = '所选文本.txt';
  final ReadOnlyWorkspaceDocument _document;

  @override
  Future<DirectorySnapshot> list(String project, String directory) async {
    if (project != SingleFileSnapshot.project || directory.isNotEmpty) {
      throw WorkspaceFault.invalidPath;
    }
    return DirectorySnapshot(const [WorkspaceEntry(name)]);
  }

  @override
  Future<WorkspaceDocument> open(String project, String relativePath) async {
    if (project != SingleFileSnapshot.project || relativePath != name) {
      throw WorkspaceFault.invalidPath;
    }
    return _document;
  }
}

/// The original workbench stays mounted. No selection outcome mutates it.
final class SingleFileButton extends StatefulWidget {
  const SingleFileButton({
    super.key,
    required this.owner,
    required this.picker,
  });
  final WorkspaceController owner;
  final SingleFilePicker picker;

  @override
  State<SingleFileButton> createState() => _SingleFileButtonState();
}

final class _SingleFileButtonState extends State<SingleFileButton> {
  SelectionRound? _pending;
  VoidCallback? _detach;
  MaterialPageRoute<void>? _viewer;
  SelectionFault? _error;

  bool get _visible =>
      mounted &&
      !widget.owner.disposed &&
      ModalRoute.of(context)?.isCurrent == true;

  void _retire() {
    final round = _pending;
    _pending = null;
    _detach?.call();
    _detach = null;
    round?.cancel();
  }

  void _cancel() {
    if (_pending != null) setState(_retire);
  }

  void _unbind() {
    _retire();
    _error = null;
    final route = _viewer;
    _viewer = null;
    if (route != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (route.isActive) route.navigator?.removeRoute(route);
      });
    }
  }

  @override
  void didUpdateWidget(SingleFileButton oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(widget.owner, oldWidget.owner) ||
        !identical(widget.picker, oldWidget.picker)) {
      _unbind();
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_visible) _retire();
  }

  @override
  void dispose() {
    _unbind();
    super.dispose();
  }

  Future<void> _choose() async {
    if (!_visible || _pending != null || _viewer != null) return;
    final round = SelectionRound();
    final owner = widget.owner;
    final editor = owner.current;
    final picker = widget.picker;
    bool current() =>
        identical(_pending, round) &&
        _visible &&
        identical(widget.owner, owner) &&
        identical(owner.current, editor) &&
        identical(widget.picker, picker);
    // Also invalidate a changed draft that was dirty before the gesture.
    owner.addListener(_cancel);
    editor?.text.addListener(_cancel);
    _detach = () {
      owner.removeListener(_cancel);
      editor?.text.removeListener(_cancel);
    };
    setState(() {
      _pending = round;
      _error = null;
    });
    final SingleFileSnapshot? snapshot;
    try {
      snapshot = await round.receive(picker, current: current);
      if (!current()) return;
    } on SelectionFault catch (error) {
      if (current()) _error = error;
      return;
    } finally {
      if (mounted && identical(_pending, round)) setState(_retire);
    }
    final file = snapshot;
    if (file == null || !_visible) return;
    final route = MaterialPageRoute<void>(
      builder: (_) => _SingleFileViewer(file),
    );
    _viewer = route;
    try {
      await Navigator.of(context).push(route);
    } finally {
      if (identical(_viewer, route)) _viewer = null;
    }
  }

  @override
  Widget build(BuildContext context) => Row(
    children: [
      TextButton(
        key: const ValueKey('single.choose'),
        onPressed: _pending == null ? _choose : _cancel,
        child: Text(_pending == null ? '只读打开单个文件' : '取消选择'),
      ),
      if (_error != null) Expanded(child: Text(_error!.label)),
    ],
  );
}

final class _SingleFileViewer extends StatefulWidget {
  const _SingleFileViewer(this.snapshot);
  final SingleFileSnapshot snapshot;

  @override
  State<_SingleFileViewer> createState() => _SingleFileViewerState();
}

final class _SingleFileViewerState extends State<_SingleFileViewer> {
  late final _work = WorkspaceController(
    project: SingleFileSnapshot.project,
    files: widget.snapshot,
  );

  @override
  void initState() {
    super.initState();
    unawaited(_work.open(SingleFileSnapshot.name));
    _work.addListener(_checkClosed);
  }

  void _checkClosed() {
    if (_work.current != null) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted &&
          ModalRoute.of(context)?.isCurrent == true &&
          _work.current == null) {
        Navigator.of(context).pop();
      }
    });
  }

  @override
  void dispose() {
    _work.removeListener(_checkClosed);
    _work.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => IdeShell(controller: _work);
}
