part of 'ide_shell.dart';

enum _DisplayAction { wrap, larger, smaller, reset, copy }

class _DisplayMenu extends StatelessWidget {
  const _DisplayMenu({required this.work, required this.buffer});
  final WorkspaceController work;
  final EditorBuffer buffer;

  @override
  Widget build(BuildContext context) {
    return PopupMenuButton<_DisplayAction>(
      key: const ValueKey('ide.options'),
      tooltip: '编辑器选项',
      enabled: buffer.ready,
      icon: const Icon(Icons.tune_rounded),
      onSelected: (action) {
        switch (action) {
          case _DisplayAction.wrap:
            work.toggleEditorWrap(buffer);
          case _DisplayAction.larger:
            work.setEditorFont(buffer, buffer.font + 1);
          case _DisplayAction.smaller:
            work.setEditorFont(buffer, buffer.font - 1);
          case _DisplayAction.reset:
            work.setEditorFont(buffer, EditorBuffer.defaultFont);
          case _DisplayAction.copy:
            unawaited(Clipboard.setData(ClipboardData(text: buffer.text.text)));
        }
      },
      itemBuilder: (context) => [
        CheckedPopupMenuItem(
          key: const ValueKey('ide.wrap'),
          value: _DisplayAction.wrap,
          checked: buffer.wrap,
          child: const Text('自动换行'),
        ),
        PopupMenuItem(
          key: const ValueKey('ide.larger'),
          value: _DisplayAction.larger,
          enabled: buffer.font < EditorBuffer.maxFont,
          child: const Text('放大文字'),
        ),
        PopupMenuItem(
          key: const ValueKey('ide.smaller'),
          value: _DisplayAction.smaller,
          enabled: buffer.font > EditorBuffer.minFont,
          child: const Text('缩小文字'),
        ),
        PopupMenuItem(
          key: const ValueKey('ide.resetSize'),
          value: _DisplayAction.reset,
          child: Text('恢复字号（当前 ' + buffer.font.toStringAsFixed(0) + '）'),
        ),
        const PopupMenuDivider(),
        const PopupMenuItem(value: _DisplayAction.copy, child: Text('复制全文')),
      ],
    );
  }
}

/// Keep the input connection, selection and controller stable on display changes.
/// Two-finger scaling changes font size, not the whole Android/Flutter viewport.
class _EditorViewport extends StatefulWidget {
  const _EditorViewport({
    super.key,
    required this.buffer,
    required this.work,
    required this.focusNode,
  });
  final FocusNode focusNode;
  final EditorBuffer buffer;
  final WorkspaceController work;

  @override
  State<_EditorViewport> createState() => _EditorViewportState();
}

class _EditorViewportState extends State<_EditorViewport> {
  final _pointers = <int, Offset>{};
  double _distance = 0;
  double _startFont = 0;

  double get _span => (_pointers.values.first - _pointers.values.last).distance;

  void _start(PointerDownEvent event) {
    _pointers[event.pointer] = event.position;
    if (_pointers.length == 2) {
      _distance = _span;
      _startFont = widget.buffer.font;
    }
  }

  void _move(PointerMoveEvent event) {
    if (!_pointers.containsKey(event.pointer)) return;
    _pointers[event.pointer] = event.position;
    if (_pointers.length == 2 && _distance > 0) {
      widget.work.setEditorFont(widget.buffer, _startFont * _span / _distance);
    }
  }

  void _end(PointerEvent event) {
    _pointers.remove(event.pointer);
    _distance = 0;
  }

  @override
  Widget build(BuildContext context) {
    final active = widget.buffer;
    return Listener(
      onPointerDown: _start,
      onPointerMove: _move,
      onPointerUp: _end,
      onPointerCancel: _end,
      child: LayoutBuilder(
        builder: (context, bounds) => SingleChildScrollView(
          key: const ValueKey('ide.horizontal'),
          scrollDirection: Axis.horizontal,
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minWidth: bounds.maxWidth,
              maxWidth: active.wrap ? bounds.maxWidth : double.infinity,
            ),
            child: IntrinsicWidth(
              child: TextField(
                key: const ValueKey('ide.text'),
                controller: active.text,
                focusNode: widget.focusNode,
                expands: true,
                minLines: null,
                maxLines: null,
                keyboardType: TextInputType.multiline,
                textAlignVertical: TextAlignVertical.top,
                autocorrect: false,
                enableSuggestions: false,
                smartQuotesType: SmartQuotesType.disabled,
                smartDashesType: SmartDashesType.disabled,
                decoration: const InputDecoration(
                  border: InputBorder.none,
                  isCollapsed: true,
                  contentPadding: EdgeInsets.all(16),
                ),
                style: TextStyle(
                  fontFamily: 'monospace',
                  fontFamilyFallback: const ['Roboto', 'sans-serif'],
                  fontSize: active.font,
                  height: 1.54,
                  color: _ink,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
