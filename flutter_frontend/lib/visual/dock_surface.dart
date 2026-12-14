part of 'zhuque_dock.dart';

class _DockSurface extends StatefulWidget {
  const _DockSurface({required this.dock, required this.wide});
  final ZhuqueDockState dock;
  final bool wide;
  @override
  State<_DockSurface> createState() => _DockSurfaceState();
}

class _DockSurfaceState extends State<_DockSurface> {
  final _visited = <DockStar, Rect>{};

  @override
  Widget build(BuildContext context) {
    final rtl = Directionality.of(context) == TextDirection.rtl;
    final dock = widget.dock;
    final panes = dock.widget.panes;
    return LayoutBuilder(
      builder: (context, box) {
        final frame = _Frame(dock._main, rtl);
        if (panes.isNotEmpty) {
          frame.layout(
            box.biggest,
            widget.wide ? dock._root : _Page(dock._selected),
            dock._selected,
          );
        }
        _visited.removeWhere((star, _) => !panes.containsKey(star));
        _visited.addAll(frame.panes);
        // A hidden panel keeps its element, text controller and last constraints.
        // TickerMode tells the browser when to release a native display lease.
        return Stack(
          fit: StackFit.expand,
          children: [
            if (frame.panes.isEmpty) const Center(child: Text('尚未接入工作窗格')),
            for (final entry in _visited.entries)
              Positioned.fromRect(
                key: ValueKey('dock-position-${entry.key.name}'),
                rect: entry.value,
                child: _pane(
                  entry.key,
                  frame.panes.containsKey(entry.key),
                  entry.value.height,
                ),
              ),
            for (final grip in frame.grips)
              Positioned.fromRect(
                key: ValueKey('dock-grip-${grip.axis.name}-${grip.id}'),
                rect: grip.rect,
                child: _ResizeHandle(
                  axis: grip.axis,
                  rtl: rtl,
                  adjust: (delta) => dock._resize(grip, delta),
                  reset: () => dock._resize(grip, null),
                ),
              ),
            if (widget.wide)
              Positioned.fill(
                child: ValueListenableBuilder<DockStar?>(
                  valueListenable: dock._drag,
                  builder: (context, source, _) => source == null
                      ? const SizedBox.shrink()
                      : Stack(
                          children: [
                            for (final entry in frame.panes.entries)
                              Positioned.fromRect(
                                rect: entry.value,
                                child: _DropZones(
                                  dock: dock,
                                  source: source,
                                  target: entry.key,
                                ),
                              ),
                          ],
                        ),
                ),
              ),
          ],
        );
      },
    );
  }

  Widget _pane(DockStar star, bool visible, double height) {
    final dock = widget.dock;
    final current = dock._selected == star;
    return Offstage(
      offstage: !visible,
      child: TickerMode(
        enabled: visible,
        child: ExcludeFocus(
          excluding: !visible,
          child: HeroMode(
            enabled: visible && current,
            child: _PaneHost(
              star: star,
              dock: dock,
              active: current,
              showHeader: widget.wide && height >= 104,
              child: dock.widget.panes[star]!,
            ),
          ),
        ),
      ),
    );
  }
}

class _PaneHost extends StatefulWidget {
  const _PaneHost({
    required this.star,
    required this.dock,
    required this.active,
    required this.showHeader,
    required this.child,
  });
  final DockStar star;
  final ZhuqueDockState dock;
  final bool active;
  final bool showHeader;
  final Widget child;
  @override
  State<_PaneHost> createState() => _PaneHostState();
}

class _PaneHostState extends State<_PaneHost> {
  final _scroll = ScrollController();
  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final star = widget.star;
    return Material(
      key: ValueKey('dock-pane-${star.name}'),
      color: colors.surface,
      clipBehavior: Clip.hardEdge,
      child: Column(
        children: [
          SizedBox(
            height: widget.showHeader ? 48 : 0,
            child: widget.showHeader
                ? _PanelBar(
                    dock: widget.dock,
                    star: star,
                    active: widget.active,
                  )
                : null,
          ),
          Expanded(
            child: Listener(
              onPointerDown: widget.active
                  ? null
                  : (_) => widget.dock.open(star),
              child: PrimaryScrollController(
                controller: _scroll,
                child: RepaintBoundary(child: widget.child),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _PanelBar extends StatelessWidget {
  const _PanelBar({
    required this.dock,
    required this.star,
    required this.active,
  });
  final ZhuqueDockState dock;
  final DockStar star;
  final bool active;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final foreground = active ? colors.primary : colors.onSurfaceVariant;
    final focused = dock._returnTo != null;
    final canPair = dock.widget.panes.length > 1;
    return DecoratedBox(
      decoration: BoxDecoration(
        border: Border(bottom: BorderSide(color: colors.outlineVariant)),
      ),
      child: Row(
        children: [
          Expanded(
            child: _Lift(
              key: ValueKey('dock-drag-${star.name}'),
              dock: dock,
              star: star,
              child: Tooltip(
                message: '${star.description} · 拖到边缘分屏，拖到中央交换',
                child: InkWell(
                  onTap: () => dock.open(star),
                  child: Row(
                    children: [
                      const SizedBox(width: 8),
                      Icon(
                        Icons.drag_indicator_rounded,
                        color: colors.onSurfaceVariant,
                        size: 16,
                      ),
                      const SizedBox(width: 4),
                      Expanded(
                        child: Text(
                          star.label,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: Theme.of(context).textTheme.titleSmall
                              ?.copyWith(
                                color: foreground,
                                fontWeight: FontWeight.w600,
                              ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
          if (canPair)
            PopupMenuButton<DockStar>(
              key: ValueKey('dock-pair-${star.name}'),
              tooltip: '选择并列页面',
              icon: const Icon(Icons.vertical_split_outlined, size: 19),
              onSelected: (other) =>
                  dock.place(other, DockPlacement.trailing, target: star),
              itemBuilder: (context) => [
                for (final other in dock.widget.panes.keys)
                  if (other != star)
                    PopupMenuItem<DockStar>(
                      key: ValueKey('dock-add-${other.name}'),
                      value: other,
                      child: Row(
                        children: [
                          Icon(other.icon, size: 18),
                          const SizedBox(width: 12),
                          Flexible(
                            child: Text(
                              other.description,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ),
                        ],
                      ),
                    ),
              ],
            ),
          if (canPair)
            _PlacementMenu(
              star: star,
              onSelect: (edge) => dock.place(star, edge),
            ),
          IconButton(
            key: ValueKey('dock-solo-${star.name}'),
            tooltip: focused ? '还原布局' : '全屏显示${star.label}',
            icon: Icon(
              focused
                  ? Icons.close_fullscreen_rounded
                  : Icons.open_in_full_rounded,
              size: 18,
            ),
            onPressed: focused ? dock.restore : () => dock.maximize(star),
          ),
          if (star != dock._main)
            IconButton(
              key: ValueKey('dock-dismiss-${star.name}'),
              tooltip: '收起${star.label}',
              icon: const Icon(Icons.close_rounded, size: 18),
              onPressed: () => dock._dismiss(star),
            ),
        ],
      ),
    );
  }
}

String _placementName(DockPlacement edge, bool rtl) => switch (edge) {
  DockPlacement.stage => '移到主区',
  DockPlacement.leading => rtl ? '移到右侧' : '移到左侧',
  DockPlacement.trailing => rtl ? '移到左侧' : '移到右侧',
  DockPlacement.above => '移到上方',
  DockPlacement.below => '移到下方',
};

class _PlacementMenu extends StatelessWidget {
  const _PlacementMenu({required this.star, required this.onSelect});
  final DockStar star;
  final ValueChanged<DockPlacement> onSelect;
  @override
  Widget build(BuildContext context) => PopupMenuButton<DockPlacement>(
    key: ValueKey('dock-place-${star.name}'),
    tooltip: '移动${star.label}',
    icon: const Icon(Icons.more_horiz_rounded, size: 20),
    onSelected: onSelect,
    itemBuilder: (context) => [
      for (final edge in DockPlacement.values)
        PopupMenuItem(
          key: ValueKey('dock-choice-${edge.name}'),
          value: edge,
          child: Text(
            _placementName(
              edge,
              Directionality.of(context) == TextDirection.rtl,
            ),
          ),
        ),
    ],
  );
}

class _Lift extends StatelessWidget {
  const _Lift({
    super.key,
    required this.dock,
    required this.star,
    required this.child,
    this.hold = false,
  });
  final ZhuqueDockState dock;
  final DockStar star;
  final Widget child;
  final bool hold;
  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final preview = Material(
      color: colors.secondaryContainer,
      borderRadius: BorderRadius.circular(8),
      elevation: 3,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
        child: Text(
          star.description,
          style: TextStyle(color: colors.onSecondaryContainer),
        ),
      ),
    );
    void start() {
      if (dock.mounted) dock._drag.value = star;
    }

    // onDragEnd is not delivered when rotation removes the drag source.
    // Both completion callbacks still run; never clear another tool's drag.
    void finish() {
      if (dock.mounted && dock._drag.value == star) dock._drag.value = null;
    }

    if (hold)
      return LongPressDraggable<DockStar>(
        data: star,
        feedback: preview,
        maxSimultaneousDrags: 1,
        dragAnchorStrategy: pointerDragAnchorStrategy,
        onDragStarted: start,
        onDragCompleted: finish,
        onDraggableCanceled: (_, _) => finish(),
        child: child,
      );
    return Draggable<DockStar>(
      data: star,
      feedback: preview,
      maxSimultaneousDrags: 1,
      dragAnchorStrategy: pointerDragAnchorStrategy,
      onDragStarted: start,
      onDragCompleted: finish,
      onDraggableCanceled: (_, _) => finish(),
      child: child,
    );
  }
}

class _DropZones extends StatelessWidget {
  const _DropZones({
    required this.dock,
    required this.source,
    required this.target,
  });
  final ZhuqueDockState dock;
  final DockStar source, target;
  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final rtl = Directionality.of(context) == TextDirection.rtl;
    Widget zone(DockPlacement edge) {
      final center = edge == DockPlacement.stage;
      final same = source == target;
      final partner = same ? dock._partner(source) : target;
      final disabled = center ? same : partner == null;
      final label = center
          ? (same ? '取消' : '放在此处')
          : (same
                ? '与${partner?.label ?? ""} · ${_placementName(edge, rtl)}'
                : _placementName(edge, rtl));
      return DragTarget<DockStar>(
        key: ValueKey('dock-drop-${target.name}-${edge.name}'),
        onWillAcceptWithDetails: (d) => !disabled && d.data == source,
        onAcceptWithDetails: (d) => dock.place(d.data, edge, target: target),
        builder: (context, over, _) => Container(
          alignment: Alignment.center,
          margin: const EdgeInsets.all(2),
          padding: const EdgeInsets.all(6),
          decoration: BoxDecoration(
            border: Border.all(
              color: over.isEmpty ? colors.outlineVariant : colors.primary,
            ),
            borderRadius: BorderRadius.circular(8),
            color: over.isEmpty
                ? colors.surface.withValues(alpha: .86)
                : colors.primaryContainer,
          ),
          child: Text(
            label,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            textAlign: TextAlign.center,
            style: Theme.of(context).textTheme.labelMedium?.copyWith(
              color: over.isEmpty
                  ? colors.onSurface
                  : colors.onPrimaryContainer,
            ),
          ),
        ),
      );
    }

    return Column(
      children: [
        Expanded(flex: 1, child: zone(DockPlacement.above)),
        Expanded(
          flex: 2,
          child: Row(
            children: [
              Expanded(child: zone(DockPlacement.leading)),
              Expanded(flex: 2, child: zone(DockPlacement.stage)),
              Expanded(child: zone(DockPlacement.trailing)),
            ],
          ),
        ),
        Expanded(flex: 1, child: zone(DockPlacement.below)),
      ],
    );
  }
}

class _ResizeHandle extends StatelessWidget {
  const _ResizeHandle({
    required this.axis,
    required this.rtl,
    required this.adjust,
    required this.reset,
  });
  final Axis axis;
  final bool rtl;
  final ValueChanged<double> adjust;
  final VoidCallback reset;

  @override
  Widget build(BuildContext context) {
    final horizontal = axis == Axis.horizontal;
    final factor = horizontal && rtl ? -1.0 : 1.0;
    final less = horizontal
        ? LogicalKeyboardKey.arrowLeft
        : LogicalKeyboardKey.arrowUp;
    final more = horizontal
        ? LogicalKeyboardKey.arrowRight
        : LogicalKeyboardKey.arrowDown;
    final label = horizontal ? '调整窗格宽度' : '调整窗格高度';
    return Semantics(
      label: label,
      hint: '拖动调整，双击复位',
      onIncrease: () => adjust(24),
      onDecrease: () => adjust(-24),
      onTap: reset,
      child: MouseRegion(
        cursor: horizontal
            ? SystemMouseCursors.resizeColumn
            : SystemMouseCursors.resizeRow,
        child: CallbackShortcuts(
          bindings: {
            SingleActivator(less): () => adjust(-24 * factor),
            SingleActivator(more): () => adjust(24 * factor),
            const SingleActivator(LogicalKeyboardKey.enter): reset,
          },
          child: Focus(
            child: Builder(
              builder: (context) {
                final focused = Focus.of(context).hasFocus;
                final colors = Theme.of(context).colorScheme;
                return GestureDetector(
                  behavior: HitTestBehavior.translucent,
                  excludeFromSemantics: true,
                  onDoubleTap: reset,
                  onHorizontalDragUpdate: horizontal
                      ? (details) => adjust(details.delta.dx * factor)
                      : null,
                  onVerticalDragUpdate: horizontal
                      ? null
                      : (details) => adjust(details.delta.dy),
                  child: IgnorePointer(
                    child: Stack(
                      alignment: Alignment.center,
                      children: [
                        Container(
                          width: horizontal ? 1 : double.infinity,
                          height: horizontal ? double.infinity : 1,
                          color: focused
                              ? colors.primary
                              : colors.outlineVariant,
                        ),
                        Container(
                          width: horizontal ? 3 : 34,
                          height: horizontal ? 34 : 3,
                          decoration: BoxDecoration(
                            color: focused ? colors.primary : colors.outline,
                            borderRadius: BorderRadius.circular(3),
                          ),
                        ),
                      ],
                    ),
                  ),
                );
              },
            ),
          ),
        ),
      ),
    );
  }
}
