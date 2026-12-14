part of 'ide_shell.dart';

class _DisplayMenu extends StatefulWidget {
  const _DisplayMenu({
    required this.activation,
    required this.goToLine,
    required this.restore,
  });
  final ValueChanged<EditorBuffer>? restore;
  final VoidCallback goToLine;
  final _EditorActivation activation;
  EditorBuffer get buffer => activation.buffer!;

  @override
  State<_DisplayMenu> createState() => _DisplayMenuState();
}

/// A menu button's State can survive a tab change. Bind the items and their
/// callbacks to the document that opened *this* route, not the current widget.
class _DisplayLease extends ChangeNotifier {
  _DisplayLease(this._work, this._buffer) : _text = _buffer.text.text {
    _work.addListener(_check);
    _buffer.text.addListener(_check);
    _status?.addListener(_refresh);
    _check();
  }

  final WorkspaceController _work;
  final EditorBuffer _buffer;
  String? _text;
  ModalRoute<dynamic>? _route;

  bool get current =>
      _text != null &&
      identical(_work.current, _buffer) &&
      _buffer.ready &&
      _buffer.text.text == _text;

  ValueListenable<SyntaxStatus>? get _status => switch (_buffer.text) {
    final SyntaxEditingController editor => editor.status,
    _ => null,
  };

  // A menu lives in the navigator overlay, beyond the workbench's lifetime.
  // Stop forwarding before the old workbench clears its syntax session.
  void _refresh() {
    if (current) notifyListeners();
  }

  void _check() {
    if (!current) revoke();
  }

  void _detach() {
    if (_text == null) return;
    _text = null;
    _work.removeListener(_check);
    _buffer.text.removeListener(_check);
    _status?.removeListener(_refresh);
  }

  void revoke() {
    _detach();
    final route = _route;
    if (route == null) return;
    _route = null;
    // Never pop a newer dialog or change the navigator while it is building.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (route.isActive) route.navigator?.removeRoute(route);
    });
    WidgetsBinding.instance.ensureVisualUpdate();
  }

  @override
  void dispose() {
    revoke();
    super.dispose();
  }

  void bind(BuildContext context) {
    final route = ModalRoute.of(context);
    if (route == null || identical(route, _route)) return;
    _route = route;
    if (!current) {
      // The project may have been replaced before the first menu frame.
      revoke();
      return;
    }
    route.popped.then((_) {
      _route = null;
      _detach();
    });
  }

  VoidCallback guard(VoidCallback action) => () {
    // PopupMenuItem invokes onTap after Navigator.pop. A synchronous route
    // observer may have switched documents in between, even A -> B -> A.
    if (!current) return;
    _detach();
    action();
  };
}

class _DisplayMenuState extends State<_DisplayMenu> {
  _DisplayLease? _lease;

  @override
  void didUpdateWidget(_DisplayMenu oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(widget.activation, oldWidget.activation)) {
      _lease?.dispose();
      _lease = null;
    }
  }

  @override
  void dispose() {
    _lease?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return PopupMenuButton<void>(
      key: const ValueKey('ide.options'),
      tooltip: '编辑器选项',
      enabled: widget.buffer.ready,
      icon: const Icon(Icons.tune_rounded),
      itemBuilder: _items,
    );
  }

  List<PopupMenuEntry<void>> _items(BuildContext context) {
    // No route or listener may be created for a retired toolbar. The text
    // controller can already have been disposed before the next frame.
    if (!mounted || !widget.activation.current || !widget.buffer.ready) {
      return const [];
    }
    _lease?.dispose();
    final owner = widget;
    final work = owner.activation.work;
    final buffer = owner.buffer;
    final lease = _lease = _DisplayLease(work, buffer);
    return [
      CheckedPopupMenuItem<void>(
        key: const ValueKey('ide.wrap'),
        checked: buffer.wrap,
        onTap: lease.guard(() => work.toggleEditorWrap(buffer)),
        child: Builder(
          builder: (context) {
            lease.bind(context);
            return const Text('自动换行');
          },
        ),
      ),
      PopupMenuItem<void>(
        key: const ValueKey('ide.larger'),
        enabled: buffer.font < EditorBuffer.maxFont,
        onTap: lease.guard(() => work.setEditorFont(buffer, buffer.font + 1)),
        child: const Text('放大文字'),
      ),
      PopupMenuItem<void>(
        key: const ValueKey('ide.smaller'),
        enabled: buffer.font > EditorBuffer.minFont,
        onTap: lease.guard(() => work.setEditorFont(buffer, buffer.font - 1)),
        child: const Text('缩小文字'),
      ),
      PopupMenuItem<void>(
        key: const ValueKey('ide.resetSize'),
        onTap: lease.guard(
          () => work.setEditorFont(buffer, EditorBuffer.defaultFont),
        ),
        child: Text('恢复字号（当前 ' + buffer.font.toStringAsFixed(0) + '）'),
      ),
      const PopupMenuDivider(),
      PopupMenuItem<void>(
        key: const ValueKey('ide.line.menu'),
        onTap: lease.guard(owner.goToLine),
        child: const Text('跳转到行…'),
      ),
      PopupMenuItem<void>(
        key: const ValueKey('ide.copy.menu'),
        onTap: lease.guard(
          () => unawaited(
            Clipboard.setData(ClipboardData(text: buffer.text.text)),
          ),
        ),
        child: const Text('复制全文'),
      ),
      if (owner.restore != null && buffer.dirty)
        PopupMenuItem<void>(
          key: const ValueKey('ide.restore'),
          enabled: _canRestore(buffer),
          onTap: lease.guard(() => owner.restore!(buffer)),
          child: const Text('放弃修改…'),
        ),
      if (buffer.text case final SyntaxEditingController code)
        PopupMenuItem<void>(
          enabled: false,
          child: Builder(
            builder: (_) => !lease.current
                ? const SizedBox.shrink()
                : ListenableBuilder(
                    listenable: lease,
                    builder: (context, _) => Text(code.status.value.label),
                  ),
          ),
        ),
    ];
  }
}

TextStyle _editorStyle(EditorBuffer active) => TextStyle(
  fontFamily: 'monospace',
  fontFamilyFallback: const ['Roboto', 'sans-serif'],
  fontSize: active.font,
  height: 1.54,
  color: SyntaxEditingController.baseColor,
);

// Match the editable's actual font and system scaler, including non-linear
// scaling. Measure one empty line, never the draft or its syntax spans.
double _editorLineHeight(BuildContext context, EditorBuffer active) {
  final painter = TextPainter(
    text: TextSpan(style: _editorStyle(active), text: ' '),
    textDirection: Directionality.of(context),
    textScaler: MediaQuery.textScalerOf(context),
    locale: Localizations.maybeLocaleOf(context),
  );
  try {
    return painter.preferredLineHeight;
  } finally {
    painter.dispose();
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
    required this.lineHeight,
    required this.search,
    required this.lines,
    required this.goToLine,
  });
  final FocusNode focusNode;
  final double lineHeight;
  final _InFileSearch search;
  final _LineGuide lines;
  final VoidCallback goToLine;
  final EditorBuffer buffer;
  final WorkspaceController work;

  @override
  State<_EditorViewport> createState() => _EditorViewportState();
}

/// Weakly keyed by buffer identity, not by path. Closing/reopening the same
/// file must not recover a former draft's view, or retain its text controller.
class _ViewOffsets {
  _ViewOffsets(TextEditingController text) {
    // Lives with the buffer, not the viewport. Never keep a previous draft
    // or apply its coordinates after an edit, including on an inactive tab.
    text.addListener(() {
      if (reading != null && !identical(reading!.source, text.text)) {
        reading = null;
      }
    });
  }

  ({String source, TextPosition at, double top})? reading;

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
    _offsets = _positions[widget.buffer] ??= _ViewOffsets(widget.buffer.text);
    _horizontal = _controller(_offsets.x);
    _vertical = _controller(_offsets.y);
    widget.search.addListener(_revealHit);
    _syntax?.status.addListener(_recolor);
  }

  SyntaxEditingController? get _syntax => switch (widget.buffer.text) {
    final SyntaxEditingController editor => editor,
    _ => null,
  };

  void _recolor() {
    if (!mounted) return;
    // A visual update only. Keep the editable element, focus and IME intact.
    setState(() {});
    _revealHit();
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
      if (identical(anchor, _offsets.y)) _offsets.reading = null;
    });
    return controller;
  }

  // Sample a point in the first readable visual row, not a clipped sliver
  // or a selection that may be pages away. No per-pixel scroll sampling.
  void _rememberRow(ScrollMetrics metrics) {
    if (!mounted ||
        _applying ||
        metrics.axis != Axis.vertical ||
        !widget.buffer.wrap ||
        !identical(widget.work.current, widget.buffer) ||
        metrics.outOfRange ||
        metrics.pixels <= metrics.minScrollExtent ||
        _offsets.y.target > metrics.maxScrollExtent)
      return;
    final render = _editable?.renderEditable;
    if (render == null || !render.attached || !render.hasSize) return;
    final source = widget.buffer.text.text;
    if (render.plainText != source) return; // Edit before the next paint.
    final inset = (render.preferredLineHeight / 2).clamp(
      0.0,
      render.size.height,
    );
    final at = render.getPositionForPoint(
      render.localToGlobal(Offset(0, inset)),
    );
    _offsets.reading = (
      source: source,
      at: at,
      top: render.getLocalRectForCaret(at).top,
    );
  }

  // Edits and enabling word wrap can change the visible text without a
  // scroll-end event. Use the *new* layout, never the old draft's position.
  void _refreshReading() {
    if (!widget.buffer.wrap) {
      _offsets.reading = null;
      return;
    }
    if (_offsets.reading != null || _offsets.y.target <= 0) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || _offsets.reading != null || !_vertical.hasClients) return;
      final position = _vertical.position;
      if (position.hasContentDimensions &&
          !position.isScrollingNotifier.value) {
        _rememberRow(position);
      }
    });
  }

  void _reflow() {
    final reading = _offsets.reading;
    if (!widget.buffer.wrap ||
        reading == null ||
        !identical(widget.work.current, widget.buffer) ||
        widget.search.range(widget.buffer) != null ||
        !_vertical.hasClients)
      return;
    final position = _vertical.position;
    if (!position.hasContentDimensions) return;
    // Narrow-to-wide reflow can start a passive animation back from beyond
    // the new range. Replace that clamp, but never interrupt a user drag.
    if (position.isScrollingNotifier.value &&
        (position.pixels <= position.maxScrollExtent || _pointers.isNotEmpty))
      return;
    final render = _editable?.renderEditable;
    if (render == null || !render.attached || !render.hasSize) return;
    final top = render.getLocalRectForCaret(reading.at).top;
    _offsets.y.target = (position.pixels + top - reading.top).clamp(
      position.minScrollExtent,
      double.infinity,
    );
    _applyOffset(
      _vertical,
      _offsets.y.target.clamp(
        position.minScrollExtent,
        position.maxScrollExtent,
      ),
    );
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
    if (oldViewport != position.viewportDimension) {
      _revealHit();
      if (horizontal && oldViewport != null) _reflow();
    }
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
    if (!position.isScrollingNotifier.value) _applyOffset(controller, target);
    return false;
  }

  void _applyOffset(ScrollController controller, double target) {
    final position = controller.position;
    if ((target - position.pixels).abs() > .01) {
      _applying = true;
      try {
        controller.jumpTo(target);
      } finally {
        _applying = false;
      }
    }
  }

  @override
  void dispose() {
    _syntax?.status.removeListener(_recolor);
    widget.search.removeListener(_revealHit);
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

  EditableTextState? get _editable {
    final editor = widget.focusNode.context
        ?.findAncestorStateOfType<EditableTextState>();
    if (editor == null ||
        !identical(editor.widget.controller, widget.buffer.text))
      return null;
    return editor;
  }

  bool _scheduled = false;
  void _revealHit() {
    if (_scheduled || widget.search.range(widget.buffer) == null) return;
    _scheduled = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _scheduled = false;
      if (!mounted) return;
      final range = widget.search.range(widget.buffer);
      final editor = _editable;
      if (range == null || editor == null) return;
      // Reveal both edges when possible; prefer the start for very long hits.
      editor.bringIntoView(range.extent);
      editor.bringIntoView(range.base);
    });
    WidgetsBinding.instance.ensureVisualUpdate();
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.lines,
      // The highlight belongs to the text surface, not the fixed gutter.
      // Give it an independent paint origin and clip after horizontal scroll.
      child: NotificationListener<ScrollEndNotification>(
        onNotification: (end) {
          _rememberRow(end.metrics);
          return false;
        },
        child: Builder(
          builder: (context) => CustomPaint(
            key: const ValueKey('ide.inFile.mark'),
            foregroundPainter: _FindMark(this, context),
            child: _surface(),
          ),
        ),
      ),
      builder: (context, surface) {
        _refreshReading();
        final count = widget.lines.index.count;
        final line = widget.lines.current;
        final width = (count.toString().length * 10.0 + 24).clamp(48.0, 96.0);
        return Row(
          textDirection: TextDirection.ltr,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SizedBox(
              width: width,
              child: Semantics(
                button: true,
                label: line == null
                    ? '跳转到行，共 $count 行'
                    : '跳转到行，当前第 $line 行，共 $count 行',
                excludeSemantics: true,
                onTap: widget.goToLine,
                child: Tooltip(
                  message: '跳转到行（Ctrl+G / ⌘G）',
                  child: Material(
                    color: _side,
                    child: InkWell(
                      key: const ValueKey('ide.lines'),
                      onTap: widget.goToLine,
                      child: CustomPaint(
                        key: const ValueKey('ide.lines.paint'),
                        painter: _LinePainter(
                          this,
                          MediaQuery.textScalerOf(context),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
            Expanded(child: surface!),
          ],
        );
      },
    );
  }

  double _padding(double height) {
    final usual = height < 64 ? 4.0 : 16.0;
    if (widget.lineHeight == 0) return usual;
    return ((height - widget.lineHeight) / 2).clamp(0.0, usual).toDouble();
  }

  Widget _surface() {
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
                      vertical: _padding(bounds.maxHeight),
                    ),
                  ),
                  style: _editorStyle(active),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// The normal selection paint disappears when the query takes focus. Draw
/// only the active match using the editor's own shaped and scrolled boxes.
class _FindMark extends CustomPainter {
  _FindMark(this.viewport, this.context)
    : super(
        repaint: Listenable.merge([
          viewport.widget.search,
          viewport._horizontal,
          viewport._vertical,
        ]),
      );
  final _EditorViewportState viewport;
  final BuildContext context;

  @override
  void paint(Canvas canvas, Size size) {
    final widget = viewport.widget;
    final range = widget.search.range(widget.buffer);
    if (range == null || size.isEmpty) return;
    final render = viewport._editable?.renderEditable;
    final root = context.findRenderObject();
    if (render == null || root == null || !render.attached) return;
    final origin = render.localToGlobal(Offset.zero, ancestor: root);
    final fill = Paint()..color = const Color(0x4affc342);
    canvas.save();
    canvas.clipRect(Offset.zero & size);
    for (final box in render.getBoxesForSelection(range)) {
      final rect = box.toRect().shift(origin);
      canvas.drawRRect(
        RRect.fromRectAndRadius(rect, const Radius.circular(2)),
        fill,
      );
    }
    canvas.restore();
  }

  @override
  bool shouldRepaint(_FindMark old) =>
      !identical(old.viewport, viewport) || viewport.widget.search.active;
}

/// Paint only visible logical starts. Deriving y from the actual shaped
/// editor avoids an assumed fixed number of rows per source line.
class _LinePainter extends CustomPainter {
  _LinePainter(this.viewport, this.scale) : super(repaint: viewport._vertical);
  final _EditorViewportState viewport;
  final TextScaler scale;

  @override
  void paint(Canvas canvas, Size size) {
    final editable = viewport._editable?.renderEditable;
    final root = viewport.context.findRenderObject();
    if (editable == null || root == null || !editable.attached || size.isEmpty)
      return;
    final lines = viewport.widget.lines;
    final model = lines.index;
    final origin = editable.localToGlobal(Offset.zero, ancestor: root);
    Rect row(int n) => editable
        .getLocalRectForCaret(TextPosition(offset: model.start(n)))
        .shift(origin);
    var first = 1;
    var high = model.count + 1;
    while (first < high) {
      final mid = (first + high) ~/ 2;
      if (row(mid).bottom <= 0) {
        first = mid + 1;
      } else {
        high = mid;
      }
    }
    canvas.save();
    canvas.clipRect(Offset.zero & size);
    final painter = TextPainter(
      textDirection: TextDirection.ltr,
      textScaler: scale,
    );
    for (var line = first; line <= model.count; line++) {
      final rect = row(line);
      if (rect.top >= size.height) break;
      final selected = lines.current == line;
      if (selected) {
        canvas.drawRect(
          Rect.fromLTWH(0, rect.top, size.width, rect.height),
          Paint()..color = _active,
        );
      }
      painter.text = TextSpan(
        text: line.toString(),
        style: TextStyle(
          color: selected ? _accent : _muted,
          fontFamily: 'monospace',
          fontSize: viewport.widget.buffer.font,
          height: 1.54,
        ),
      );
      painter.layout();
      final factor = ((size.width - 12) / painter.width).clamp(0.0, 1.0);
      canvas.save();
      canvas.scale(factor);
      painter.paint(
        canvas,
        Offset(
          (size.width - 6) / factor - painter.width,
          rect.center.dy / factor - painter.height / 2,
        ),
      );
      canvas.restore();
    }
    painter.dispose();
    canvas.restore();
  }

  @override
  bool shouldRepaint(_LinePainter oldDelegate) => true;
}
