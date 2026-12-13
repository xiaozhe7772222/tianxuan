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

/// Weakly keyed by buffer identity, not by path. Closing/reopening the same
/// file must not recover a former draft's view, or retain its text controller.
class _ViewOffsets {
  final x = _ScrollAnchor();
  final y = _ScrollAnchor();
}

class _ScrollAnchor {
  double target = 0;
  double? viewport;
  double? limit;
}

class _EditorViewportState extends State<_EditorViewport> {
  static final _positions = Expando<_ViewOffsets>('editor scroll anchors');
  late final _ViewOffsets _offsets;
  late final ScrollController _horizontal;
  late final ScrollController _vertical;
  bool _applying = false;

  @override
  void initState() {
    super.initState();
    _offsets = _positions[widget.buffer] ??= _ViewOffsets();
    _horizontal = _controller(_offsets.x);
    _vertical = _controller(_offsets.y);
  }

  ScrollController _controller(_ScrollAnchor anchor) {
    final controller = ScrollController(
      initialScrollOffset: anchor.target,
      keepScrollOffset: false,
    );
    controller.addListener(() {
      if (_applying || !controller.hasClients) return;
      final position = controller.position;
      if (!position.hasContentDimensions || position.outOfRange) return;
      // EditableText can animate itself back into bounds after a height
      // change. That passive clamp is not a new request to leave the old line.
      if (anchor.target > position.maxScrollExtent &&
          position.pixels >= position.maxScrollExtent - .01)
        return;
      // User scrolling and caret movement supersede previous positions.
      anchor.target = position.pixels;
    });
    return controller;
  }

  bool _metricsChanged(ScrollMetricsNotification event) {
    final horizontal = event.metrics.axis == Axis.horizontal;
    final controller = horizontal ? _horizontal : _vertical;
    final anchor = horizontal ? _offsets.x : _offsets.y;
    if (!mounted || !controller.hasClients) return false;
    final position = controller.position;
    if (!position.hasContentDimensions) return false;
    final oldViewport = anchor.viewport;
    final oldLimit = anchor.limit;
    anchor.viewport = position.viewportDimension;
    anchor.limit = position.maxScrollExtent;

    // Layout may clamp the visible offset when a pane widens or is hidden.
    // Keep the requested position so the original size can reveal it again.
    final target = anchor.target
        .clamp(position.minScrollExtent, position.maxScrollExtent)
        .toDouble();
    if (oldViewport != null &&
        oldLimit != null &&
        oldLimit > position.maxScrollExtent &&
        oldViewport + oldLimit >
            position.viewportDimension + position.maxScrollExtent + .5) {
      // The total laid-out span shrank, not just the available scroll range.
      // In particular, short text can shrink EditableText's own viewport.
      // Do not resurrect a removed section when content grows again.
      anchor.target = target;
    }
    if (position.isScrollingNotifier.value) return false;
    if ((target - position.pixels).abs() > .01) {
      _applying = true;
      try {
        controller.jumpTo(target);
      } finally {
        _applying = false;
      }
    }
    return false;
  }

  @override
  void dispose() {
    _horizontal.dispose();
    _vertical.dispose();
    super.dispose();
  }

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
    return NotificationListener<ScrollMetricsNotification>(
      onNotification: _metricsChanged,
      child: Listener(
        onPointerDown: _start,
        onPointerMove: _move,
        onPointerUp: _end,
        onPointerCancel: _end,
        child: LayoutBuilder(
          builder: (context, bounds) => SingleChildScrollView(
            key: const ValueKey('ide.horizontal'),
            controller: _horizontal,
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
                  scrollController: _vertical,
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
                  decoration: InputDecoration(
                    border: InputBorder.none,
                    isCollapsed: true,
                    contentPadding: EdgeInsets.symmetric(
                      horizontal: 16,
                      vertical: bounds.maxHeight < 64 ? 4 : 16,
                    ),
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
      ),
    );
  }
}
