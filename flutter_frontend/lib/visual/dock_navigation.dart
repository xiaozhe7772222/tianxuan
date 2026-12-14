part of 'zhuque_dock.dart';

class _DockHeader extends StatelessWidget {
  const _DockHeader({
    required this.wide,
    required this.selected,
    required this.title,
    required this.titleAction,
    required this.onProject,
    required this.onSheet,
    required this.onDiagnostics,
  });
  final bool wide;
  final DockStar selected;
  final String? title;
  final String titleAction;
  final VoidCallback? onProject;
  final VoidCallback onSheet;
  final VoidCallback? onDiagnostics;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final project = title?.trim();
    final text = project == null || project.isEmpty
        ? (onProject != null ? titleAction : '天玄')
        : project;
    return Material(
      type: MaterialType.transparency,
      child: LayoutBuilder(
        builder: (context, box) {
          return Row(
            children: [
              if (!wide && box.maxWidth >= 300)
                const Padding(
                  padding: EdgeInsetsDirectional.only(start: 12),
                  child: ZhuqueMark(size: 32),
                ),
              if (box.maxWidth > 208)
                Expanded(
                  child: Align(
                    alignment: AlignmentDirectional.centerStart,
                    child: Tooltip(
                      message: onProject == null ? text : titleAction,
                      child: InkWell(
                        key: const ValueKey('dock-project'),
                        onTap: onProject,
                        borderRadius: BorderRadius.circular(16),
                        child: SizedBox(
                          height: 48,
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              if (wide)
                                Icon(
                                  Icons.folder_open_outlined,
                                  size: 20,
                                  color: colors.primary,
                                ),
                              const SizedBox(width: 8),
                              Flexible(
                                child: Text(
                                  text,
                                  style: theme.textTheme.titleSmall,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                ),
                              ),
                              if (onProject != null)
                                const Icon(Icons.expand_more_rounded, size: 18),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              SizedBox(
                width: math.min(box.maxWidth, wide ? 148 : 112),
                child: Tooltip(
                  message: wide ? '选择或固定窗格' : '打开全部工具',
                  child: InkWell(
                    key: const ValueKey('dock-capsule'),
                    borderRadius: BorderRadius.circular(30),
                    onTap: onSheet,
                    child: Container(
                      alignment: Alignment.center,
                      height: 48,
                      decoration: ShapeDecoration(
                        color: colors.surfaceContainerHigh,
                        shape: StadiumBorder(
                          side: BorderSide(color: colors.outlineVariant),
                        ),
                      ),
                      padding: const EdgeInsets.symmetric(horizontal: 10),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Icon(
                            wide
                                ? Icons.dashboard_customize_outlined
                                : selected.icon,
                            size: 18,
                            color: colors.primary,
                          ),
                          const SizedBox(width: 6),
                          Flexible(
                            child: Text(
                              wide ? '窗格布局' : selected.compact,
                              style: theme.textTheme.labelLarge,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ),
                          const Icon(Icons.unfold_more_rounded, size: 16),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
              if (onDiagnostics != null && box.maxWidth > 168)
                IconButton(
                  key: const ValueKey('dock-diagnostics'),
                  tooltip: DockStar.diagnostics.description,
                  isSelected: selected == DockStar.diagnostics,
                  selectedIcon: Icon(Icons.hub, color: colors.primary),
                  icon: const Icon(Icons.hub_outlined),
                  onPressed: onDiagnostics,
                )
              else if (box.maxWidth > 168)
                const SizedBox(width: 8),
            ],
          );
        },
      ),
    );
  }
}

class _StarRail extends StatelessWidget {
  const _StarRail({
    required this.labels,
    required this.toggle,
    required this.selected,
    required this.panes,
    required this.onOpen,
  });
  final bool labels;
  final VoidCallback toggle;
  final DockStar selected;
  final Map<DockStar, Widget> panes;
  final ValueChanged<DockStar> onOpen;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Material(
      key: const ValueKey('dock-rail'),
      color: theme.colorScheme.surfaceContainerLowest.withValues(alpha: .58),
      child: SingleChildScrollView(
        primary: false,
        padding: const EdgeInsets.symmetric(horizontal: 8),
        child: Column(
          children: [
            SizedBox(
              height: 64,
              child: Row(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  const ZhuqueMark(size: 36),
                  if (labels) ...[
                    const SizedBox(width: 8),
                    Flexible(
                      child: Text(
                        '天玄',
                        style: theme.textTheme.titleLarge?.copyWith(
                          letterSpacing: 3,
                          fontWeight: FontWeight.w700,
                        ),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                  ],
                ],
              ),
            ),
            IconButton(
              key: const ValueKey('dock-fold'),
              tooltip: labels ? '收起星轨' : '展开星轨',
              icon: Icon(labels ? Icons.menu_open_rounded : Icons.menu_rounded),
              onPressed: toggle,
            ),
            const SizedBox(height: 12),
            for (final star in _seven)
              Padding(
                padding: const EdgeInsets.only(bottom: 8),
                child: _StarTab(
                  star: star,
                  selected: selected == star,
                  showNames: labels,
                  onTap: panes.containsKey(star) ? () => onOpen(star) : null,
                ),
              ),
          ],
        ),
      ),
    );
  }
}

class _BottomOrbit extends StatelessWidget {
  const _BottomOrbit({
    required this.selected,
    required this.panes,
    required this.onOpen,
  });
  final DockStar selected;
  final Map<DockStar, Widget> panes;
  final ValueChanged<DockStar> onOpen;

  @override
  Widget build(BuildContext context) {
    return Material(
      key: const ValueKey('dock-bottom'),
      color: Theme.of(context).colorScheme.surfaceContainerLow,
      child: LayoutBuilder(
        builder: (context, box) {
          final width = math.max(48.0, box.maxWidth / _seven.length);
          return SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            primary: false,
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (final star in _seven)
                  SizedBox(
                    width: width,
                    child: _StarTab(
                      star: star,
                      selected: selected == star,
                      bottom: true,
                      onTap: panes.containsKey(star)
                          ? () => onOpen(star)
                          : null,
                    ),
                  ),
              ],
            ),
          );
        },
      ),
    );
  }
}

class _StarTab extends StatelessWidget {
  const _StarTab({
    required this.star,
    required this.selected,
    required this.onTap,
    this.bottom = false,
    this.showNames = false,
  });
  final DockStar star;
  final bool selected;
  final VoidCallback? onTap;
  final bool bottom;
  final bool showNames;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final foreground = onTap == null
        ? theme.disabledColor
        : selected
        ? colors.onPrimaryContainer
        : colors.onSurfaceVariant;
    final icon = Icon(star.icon, size: 22, color: foreground);
    final accessible = onTap == null
        ? '${star.description}，未接'
        : star.description;
    final small = theme.textTheme.labelSmall?.copyWith(color: foreground);
    return Semantics(
      button: true,
      selected: selected,
      enabled: onTap != null,
      label: accessible,
      child: Tooltip(
        message: accessible,
        excludeFromSemantics: true,
        child: Material(
          color: selected ? colors.primaryContainer : Colors.transparent,
          borderRadius: BorderRadius.circular(16),
          child: InkWell(
            key: ValueKey('dock-tab-${star.name}'),
            onTap: onTap,
            borderRadius: BorderRadius.circular(16),
            child: ExcludeSemantics(
              child: CustomPaint(
                foregroundPainter: _StarJoint(
                  star.index,
                  bottom,
                  Directionality.of(context),
                  selected,
                  selected ? colors.onPrimaryContainer : colors.primary,
                ),
                child: ConstrainedBox(
                  constraints: BoxConstraints(
                    minHeight: bottom ? 68 : 56,
                    minWidth: 48,
                  ),
                  child: showNames
                      ? Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 12,
                            vertical: 8,
                          ),
                          child: Row(
                            children: [
                              icon,
                              const SizedBox(width: 12),
                              Expanded(
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  mainAxisAlignment: MainAxisAlignment.center,
                                  children: [
                                    Text(
                                      star.label,
                                      style: theme.textTheme.titleSmall
                                          ?.copyWith(color: foreground),
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                    Text(
                                      star.star,
                                      style: small,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                  ],
                                ),
                              ),
                            ],
                          ),
                        )
                      : Column(
                          mainAxisAlignment: MainAxisAlignment.center,
                          children: [
                            if (bottom) const SizedBox(height: 6),
                            icon,
                            if (bottom) ...[
                              const SizedBox(height: 3),
                              Flexible(
                                child: Text(
                                  star.compact,
                                  style: small,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                ),
                              ),
                            ],
                          ],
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
