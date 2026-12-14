part of 'ide_shell.dart';

bool _canRestore(EditorBuffer buffer) {
  final composing = buffer.text.value.composing;
  return buffer.ready &&
      buffer.dirty &&
      !buffer.saving &&
      (!composing.isValid || composing.isCollapsed);
}

/// One review belongs to a single workspace, buffer and draft revision.
/// A host can replace text without flipping dirty, so watch the text itself
/// as well as the active buffer. Invalidation sticks even after an undo.
class _DraftReview {
  _DraftReview(this._owner, this._buffer, {this.restoreOnly = false})
    : _draft = _buffer.text.text,
      _base = _buffer.savedText;

  final bool restoreOnly;
  final WorkspaceController _owner;
  final EditorBuffer _buffer;
  final String _draft;
  final String? _base;
  DialogRoute<_Decision>? _route;
  bool _cancelled = false;
  bool _committing = false;

  bool get _current =>
      !_cancelled &&
      identical(_owner.current, _buffer) &&
      _buffer.text.text == _draft &&
      (!restoreOnly || _canRestore(_buffer)) &&
      (_committing ||
          (_buffer.dirty && !_buffer.saving && _buffer.savedText == _base));

  void _watch() {
    if (!_current) cancel();
  }

  void cancel() {
    if (_cancelled) return;
    _cancelled = true;
    final route = _route;
    if (route == null) return;
    // The notification can occur while the host is rebuilding. Revoke the
    // decision synchronously, then remove only this route after the frame.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (identical(_route, route) && route.isActive) {
        route.navigator?.removeRoute(route);
      }
    });
    WidgetsBinding.instance.ensureVisualUpdate();
  }

  Future<bool> resolve(BuildContext context) async {
    if (!_current) return false;
    final nav = Navigator.of(context, rootNavigator: true);
    final route = DialogRoute<_Decision>(
      context: context,
      themes: InheritedTheme.capture(from: context, to: nav.context),
      builder: (_) => _cancelled
          ? const SizedBox.shrink()
          : _SavePrompt(path: _buffer.path, restoreOnly: restoreOnly),
    );
    _route = route;
    final _Decision? decision;
    _owner.addListener(_watch);
    _buffer.text.addListener(_watch);
    try {
      decision = await nav.push(route);
      _route = null;
      if (decision == null || !_current) return false;
      if (restoreOnly != (decision == _Decision.restore)) return false;
      if (decision == _Decision.save) {
        // A confirmed write owns its submitted snapshot. A new edit or tab
        // change can still veto closing the tab, not cancel the write.
        _committing = true;
        if (!await _owner.save(_buffer) || !_current) return false;
      }
    } finally {
      _route = null;
      _owner.removeListener(_watch);
      _buffer.text.removeListener(_watch);
    }
    if (restoreOnly) {
      // No await between the last guard and this single editing-value change.
      // The base is an in-memory snapshot, not the current state of the disk.
      final original = _base;
      if (original == null || !_current) return false;
      _buffer.text.value = TextEditingValue(
        text: original,
        selection: TextSelection.collapsed(offset: original.length),
      );
      return true;
    }
    return _owner.close(_buffer, discard: decision == _Decision.discard);
  }
}

/// The title, full path and every decision share a single scrollable area.
/// AlertDialog.scrollable would still reserve a fixed-height action bar,
/// which can exceed the whole available window once the IME is visible.
class _SavePrompt extends StatefulWidget {
  const _SavePrompt({required this.path, required this.restoreOnly});
  final bool restoreOnly;
  final String path;

  @override
  State<_SavePrompt> createState() => _SavePromptState();
}

class _SavePromptState extends State<_SavePrompt> {
  // Never open the next file's prompt at the previous file's discard action.
  final _scroll = ScrollController(keepScrollOffset: false);

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  void _finish([_Decision? decision]) {
    if (ModalRoute.of(context)?.isCurrent == true) {
      Navigator.of(context).pop(decision);
    }
  }

  @override
  Widget build(BuildContext context) {
    return Dialog(
      semanticsRole: SemanticsRole.alertDialog,
      insetPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
      constraints: const BoxConstraints(maxWidth: 460),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
      clipBehavior: Clip.antiAlias,
      backgroundColor: Colors.white,
      child: Semantics(
        scopesRoute: true,
        explicitChildNodes: true,
        child: Scrollbar(
          controller: _scroll,
          thumbVisibility: true,
          child: SingleChildScrollView(
            key: ValueKey(
              widget.restoreOnly ? 'ide.restore.scroll' : 'ide.unsaved.scroll',
            ),
            controller: _scroll,
            padding: const EdgeInsets.fromLTRB(16, 8, 12, 8),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Expanded(
                      flex: 6,
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Semantics(
                            header: true,
                            namesRoute: true,
                            child: Text(
                              widget.restoreOnly ? '放弃修改？' : '保存修改？',
                              style: const TextStyle(
                                fontSize: 17,
                                fontWeight: FontWeight.w600,
                                color: _ink,
                              ),
                            ),
                          ),
                          const SizedBox(height: 3),
                          Text(
                            widget.path,
                            style: const TextStyle(fontSize: 13, color: _muted),
                          ),
                        ],
                      ),
                    ),
                    Flexible(
                      flex: 5,
                      child: Align(
                        alignment: Alignment.topRight,
                        child: TextButton(
                          onPressed: _finish,
                          child: const Text('继续编辑'),
                        ),
                      ),
                    ),
                  ],
                ),
                if (widget.restoreOnly)
                  const Padding(
                    padding: EdgeInsets.only(top: 8),
                    child: Text(
                      '将丢弃未保存的改动，恢复到最近一次成功打开或保存时的内容。不会重新读取文件或关闭标签页。',
                      style: TextStyle(color: _ink, fontSize: 14),
                    ),
                  ),
                const SizedBox(height: 8),
                Wrap(
                  alignment: WrapAlignment.end,
                  spacing: 8,
                  runSpacing: 4,
                  children: [
                    TextButton(
                      key: widget.restoreOnly
                          ? const ValueKey('ide.restore.confirm')
                          : null,
                      style: TextButton.styleFrom(
                        foregroundColor: const Color(0xffac2828),
                      ),
                      onPressed: () => _finish(
                        widget.restoreOnly
                            ? _Decision.restore
                            : _Decision.discard,
                      ),
                      child: const Text('放弃修改'),
                    ),
                    if (!widget.restoreOnly)
                      FilledButton(
                        onPressed: () => _finish(_Decision.save),
                        child: const Text('保存并关闭'),
                      ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
