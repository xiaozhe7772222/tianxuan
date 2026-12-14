part of 'zhuque_dock.dart';

class _DockSurface extends StatefulWidget {
  const _DockSurface({
    required this.panes,
    required this.candidates,
    required this.main,
    required this.selected,
    required this.pins,
    required this.onPin,
    required this.onOpen,
    required this.wide,
    required this.solo,
    required this.onSolo,
  });

  final Map<DockStar, Widget> panes;
  final List<DockStar> candidates;
  final DockStar main;
  final DockStar selected;
  final Set<DockStar> pins;
  final ValueChanged<DockStar> onPin;
  final ValueChanged<DockStar> onOpen;
  final bool wide;
  final bool solo;
  final VoidCallback onSolo;

  @override
  State<_DockSurface> createState() => _DockSurfaceState();
}

class _DockSurfaceState extends State<_DockSurface> {
  final _geometry = _DockGeometry();
  final _visited = <DockStar, Rect>{};

  @override
  Widget build(BuildContext context) {
    final rtl = Directionality.of(context) == TextDirection.rtl;
    return LayoutBuilder(
      builder: (context, box) {
        final frame = _geometry.layout(
          size: box.biggest,
          rtl: rtl,
          main: widget.main,
          candidates: widget.candidates,
        );
        // Keep one key and last constraints across rotations and pin changes.
        // No hidden native view mounts on startup just to fill a slot.
        _visited.removeWhere((star, _) => !widget.panes.containsKey(star));
        _visited.addAll(frame.panes);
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
            for (final handle in frame.handles)
              Positioned.fromRect(
                key: ValueKey('dock-grip-${handle.axis.name}-${handle.index}'),
                rect: handle.rect,
                child: _ResizeHandle(
                  axis: handle.axis,
                  rtl: rtl,
                  adjust: (delta) =>
                      setState(() => _geometry.adjust(frame, handle, delta)),
                  reset: () => setState(() => _geometry.reset(frame, handle)),
                ),
              ),
          ],
        );
      },
    );
  }

  Widget _pane(DockStar star, bool visible, double height) {
    final current = widget.selected == star;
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
              active: current,
              showHeader: widget.wide && height >= 144,
              pinned: widget.pins.contains(star),
              solo: widget.solo,
              onPin: () => widget.onPin(star),
              onFocus: () => widget.onOpen(star),
              onSolo: () {
                if (!current) widget.onOpen(star);
                widget.onSolo();
              },
              child: widget.panes[star]!,
            ),
          ),
        ),
      ),
    );
  }
}

/// Each visible column owns its scroll position. The supplied content is not
/// wrapped in an extra scrolling region.
class _PaneHost extends StatefulWidget {
  const _PaneHost({
    required this.star,
    required this.active,
    required this.showHeader,
    required this.pinned,
    required this.solo,
    required this.onPin,
    required this.onFocus,
    required this.onSolo,
    required this.child,
  });
  final DockStar star;
  final bool active;
  final bool showHeader;
  final bool pinned;
  final bool solo;
  final VoidCallback onPin;
  final VoidCallback onFocus;
  final VoidCallback onSolo;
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
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final star = widget.star;
    final highlight = widget.active ? colors.primary : colors.onSurfaceVariant;
    final header = widget.showHeader;
    return Material(
      key: ValueKey('dock-pane-${star.name}'),
      color: colors.surface,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(header ? 16 : 0),
        side: header
            ? BorderSide(
                color: widget.active
                    ? colors.primary.withValues(alpha: .46)
                    : colors.outlineVariant,
              )
            : BorderSide.none,
      ),
      child: Column(
        children: [
          SizedBox(
            height: header ? 48 : 0,
            child: !header
                ? null
                : ColoredBox(
                    color: colors.surfaceContainerLow,
                    child: Row(
                      children: [
                        Expanded(
                          child: InkWell(
                            onTap: widget.onFocus,
                            child: SizedBox(
                              height: 48,
                              child: Row(
                                children: [
                                  const SizedBox(width: 14),
                                  Icon(star.icon, size: 18, color: highlight),
                                  const SizedBox(width: 8),
                                  Expanded(
                                    child: Text(
                                      star.description,
                                      style: theme.textTheme.titleSmall
                                          ?.copyWith(color: highlight),
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ),
                        ),
                        _PinButton(
                          star: star,
                          pinned: widget.pinned,
                          onTap: widget.onPin,
                        ),
                        IconButton(
                          key: ValueKey('dock-solo-${star.name}'),
                          tooltip: widget.solo ? '还原窗格' : '仅看${star.label}',
                          icon: Icon(
                            widget.solo
                                ? Icons.close_fullscreen_rounded
                                : Icons.open_in_full_rounded,
                            size: 18,
                          ),
                          onPressed: widget.onSolo,
                        ),
                      ],
                    ),
                  ),
          ),
          Expanded(
            child: Listener(
              onPointerDown: widget.active ? null : (_) => widget.onFocus(),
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
                  behavior: HitTestBehavior.opaque,
                  excludeFromSemantics: true,
                  onDoubleTap: reset,
                  onHorizontalDragUpdate: horizontal
                      ? (details) => adjust(details.delta.dx * factor)
                      : null,
                  onVerticalDragUpdate: horizontal
                      ? null
                      : (details) => adjust(details.delta.dy),
                  child: Center(
                    child: Container(
                      width: horizontal ? 4 : 44,
                      height: horizontal ? 44 : 4,
                      decoration: BoxDecoration(
                        color: focused ? colors.primary : colors.outline,
                        borderRadius: BorderRadius.circular(8),
                      ),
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

class _PinButton extends StatelessWidget {
  const _PinButton({
    required this.star,
    required this.pinned,
    required this.onTap,
  });
  final DockStar star;
  final bool pinned;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return IconButton(
      key: ValueKey('dock-pin-${star.name}'),
      tooltip: '${pinned ? '取消固定' : '固定'}${star.label}',
      icon: Icon(
        pinned ? Icons.push_pin_rounded : Icons.push_pin_outlined,
        color: pinned ? Theme.of(context).colorScheme.primary : null,
        size: 18,
      ),
      onPressed: onTap,
    );
  }
}
