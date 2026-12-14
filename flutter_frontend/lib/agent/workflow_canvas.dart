part of 'workflow_desk.dart';

const _card = Size(210, 86);
const _gutter = 30.0;

class _WorkflowCanvas extends StatefulWidget {
  const _WorkflowCanvas({
    required this.graph,
    required this.size,
    required this.focus,
    required this.onSelect,
    super.key,
  });
  final FlowGraph graph;
  final Size size;
  final int focus;
  final ValueChanged<int> onSelect;
  @override
  State<_WorkflowCanvas> createState() => _WorkflowCanvasState();
}

class _WorkflowCanvasState extends State<_WorkflowCanvas> {
  final _transform = TransformationController();
  late Size _surface;
  late List<Offset> _positions;

  @override
  void initState() {
    super.initState();
    _place();
  }

  @override
  void didUpdateWidget(_WorkflowCanvas old) {
    super.didUpdateWidget(old);
    final a = old.graph.nodes;
    final b = widget.graph.nodes;
    if (old.size != widget.size ||
        a.length != b.length ||
        a.indexed.any((p) => p.$2.x != b[p.$1].x || p.$2.y != b[p.$1].y)) {
      _place();
    }
  }

  @override
  void dispose() {
    _transform.dispose();
    super.dispose();
  }

  void _place() {
    final nodes = widget.graph.nodes;
    final left = nodes.map((n) => n.x).reduce(math.min);
    final top = nodes.map((n) => n.y).reduce(math.min);
    _positions = [
      for (final node in nodes)
        Offset(node.x - left + _gutter, node.y - top + _gutter),
    ];
    _surface = Size(
      _positions.map((p) => p.dx).reduce(math.max) + _card.width + _gutter,
      _positions.map((p) => p.dy).reduce(math.max) + _card.height + _gutter,
    );
    if (_fitScale >= .68) {
      fit();
    } else {
      focusNode(widget.focus);
    }
  }

  double get _fitScale => math
      .min(
        widget.size.width / _surface.width,
        widget.size.height / _surface.height,
      )
      .clamp(.0001, 1.25);

  void _center(Offset point, double scale) {
    final delta = widget.size.center(Offset.zero) - point * scale;
    _transform.value = Matrix4.diagonal3Values(scale, scale, 1)
      ..setTranslationRaw(delta.dx, delta.dy, 0);
  }

  void fit() => _center(_surface.center(Offset.zero), _fitScale);

  void focusNode(int index) {
    final scale = math
        .min(
          widget.size.width / (_card.width + 20),
          widget.size.height / (_card.height + 12),
        )
        .clamp(.01, 1.1);
    _center(_positions[index] + _card.center(Offset.zero), scale);
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final nodes = widget.graph.nodes;
    return ColoredBox(
      color: colors.surfaceContainerLowest,
      child: CustomPaint(
        painter: _Mesh(colors.outlineVariant),
        child: InteractiveViewer(
          key: const Key('workflow-canvas'),
          transformationController: _transform,
          constrained: false,
          minScale: _fitScale * .7,
          maxScale: 3,
          boundaryMargin: const EdgeInsets.all(double.infinity),
          child: SizedBox.fromSize(
            size: _surface,
            child: CustomPaint(
              painter: _Links(
                _positions,
                widget.graph.edges,
                widget.focus,
                colors,
              ),
              child: Stack(
                children: [
                  for (final (i, point) in _positions.indexed)
                    Positioned.fromRect(
                      rect: point & _card,
                      child: _NodeCard(
                        node: nodes[i],
                        index: i,
                        selected: i == widget.focus,
                        action: () => widget.onSelect(i),
                      ),
                    ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _NodeCard extends StatelessWidget {
  const _NodeCard({
    required this.node,
    required this.index,
    required this.selected,
    required this.action,
  });
  final GraphNode node;
  final int index;
  final bool selected;
  final VoidCallback action;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final accent = switch (node.state) {
      GraphState.failed => colors.error,
      GraphState.waitingApproval => colors.tertiary,
      GraphState.running || GraphState.streaming => colors.primary,
      _ => selected ? colors.primary : colors.secondary,
    };
    return Semantics(
      button: true,
      selected: selected,
      child: Material(
        color: colors.surfaceContainerLow,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(16),
          side: BorderSide(
            color: selected ? accent : colors.outlineVariant,
            width: selected ? 1.8 : 1,
          ),
        ),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: action,
          child: Padding(
            padding: const EdgeInsets.all(12),
            child: Row(
              children: [
                Text(
                  (index + 1).toString().padLeft(2, '0'),
                  style: theme.textTheme.labelLarge?.copyWith(
                    color: accent,
                    fontWeight: FontWeight.bold,
                  ),
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: [
                      Flexible(
                        child: Text(
                          node.title,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.textTheme.titleSmall,
                        ),
                      ),
                      const SizedBox(height: 3),
                      Flexible(
                        child: Text(
                          _summary(node),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.textTheme.labelMedium?.copyWith(
                            color: accent,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _Mesh extends CustomPainter {
  const _Mesh(this.color);
  final Color color;
  @override
  void paint(Canvas canvas, Size size) {
    final pen = Paint()..color = color.withValues(alpha: .55);
    for (double x = 12; x < size.width; x += 24) {
      for (double y = 12; y < size.height; y += 24) {
        canvas.drawCircle(Offset(x, y), 1, pen);
      }
    }
  }

  @override
  bool shouldRepaint(_Mesh old) => old.color != color;
}

class _Links extends CustomPainter {
  const _Links(this.positions, this.edges, this.focus, this.colors);
  final List<Offset> positions;
  final List<(int, int)> edges;
  final int focus;
  final ColorScheme colors;
  @override
  void paint(Canvas canvas, Size size) {
    final line = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2;
    for (final (from, to) in edges) {
      line.color = from == focus || to == focus
          ? colors.primary
          : colors.outline;
      final a = positions[from] + Offset(_card.width, _card.height / 2);
      final b = positions[to] + Offset(0, _card.height / 2);
      final bend = math.max(22.0, (b.dx - a.dx).abs() * .45);
      final path = Path()
        ..moveTo(a.dx, a.dy)
        ..cubicTo(a.dx + bend, a.dy, b.dx - bend, b.dy, b.dx, b.dy)
        ..moveTo(b.dx - 7, b.dy - 4)
        ..lineTo(b.dx, b.dy)
        ..lineTo(b.dx - 7, b.dy + 4);
      canvas.drawPath(path, line);
    }
  }

  @override
  bool shouldRepaint(_Links old) =>
      old.colors != colors ||
      old.focus != focus ||
      positions != old.positions ||
      edges != old.edges;
}
