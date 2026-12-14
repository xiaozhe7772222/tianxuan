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

class _ActivityStrip extends StatelessWidget {
  const _ActivityStrip({required this.dock});
  final ZhuqueDockState dock;
  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Material(
      key: const ValueKey('dock-rail'),
      color: colors.surfaceContainerLow.withValues(alpha: .76),
      child: SingleChildScrollView(
        primary: false,
        child: Column(
          children: [
            const SizedBox(
              height: 54,
              child: Center(child: ZhuqueMark(size: 32)),
            ),
            const SizedBox(height: 8),
            for (final star in _seven)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 3),
                child: _tool(context, star, colors),
              ),
          ],
        ),
      ),
    );
  }

  Widget _tool(BuildContext context, DockStar star, ColorScheme colors) {
    final active = dock._selected == star;
    final available = dock.widget.panes.containsKey(star);
    final icon = IconButton(
      key: ValueKey('dock-tab-${star.name}'),
      tooltip: available ? star.description : '${star.description}，未接',
      isSelected: active,
      onPressed: available ? () => dock.open(star) : null,
      style: IconButton.styleFrom(
        minimumSize: const Size.square(48),
        fixedSize: const Size.square(48),
        foregroundColor: active ? colors.primary : colors.onSurfaceVariant,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
      ),
      icon: Icon(star.icon, size: 21),
    );
    final tile = Stack(
      alignment: AlignmentDirectional.centerStart,
      children: [
        icon,
        if (active)
          IgnorePointer(
            child: Container(
              width: 3,
              height: 20,
              decoration: BoxDecoration(
                color: colors.primary,
                borderRadius: BorderRadius.circular(2),
              ),
            ),
          ),
      ],
    );
    if (!available) return tile;
    // Let touch long-press start the drag; a competing IconButton tooltip
    // otherwise wins the gesture. Hover and accessibility labels remain.
    return TooltipTheme(
      data: TooltipTheme.of(context)
          .copyWith(triggerMode: TooltipTriggerMode.manual),
      child: _Lift(dock: dock, star: star, hold: true, child: tile),
    );
  }
}

class _ProjectShelf extends StatelessWidget {
  const _ProjectShelf({required this.dock});
  final ZhuqueDockState dock;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final title = dock.widget.title?.trim();
    final active = dock._selected == DockStar.workspace;
    return Material(
      key: const ValueKey('dock-shelf'),
      color: colors.surfaceContainerLow,
      child: DecoratedBox(
        decoration: BoxDecoration(
          border: BorderDirectional(
            end: BorderSide(color: colors.outlineVariant),
          ),
        ),
        child: LayoutBuilder(
          builder: (context, box) => Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (box.maxHeight >= 160 &&
                  dock.widget.panes.containsKey(DockStar.workspace))
                Padding(
                  padding: const EdgeInsets.fromLTRB(10, 12, 10, 8),
                  child: Material(
                    color: active
                        ? colors.surfaceContainerHighest
                        : Colors.transparent,
                    borderRadius: BorderRadius.circular(10),
                    child: InkWell(
                      key: const ValueKey('dock-current-project'),
                      borderRadius: BorderRadius.circular(10),
                      onTap: () =>
                          dock.place(DockStar.workspace, DockPlacement.stage),
                      child: SizedBox(
                        height: 48,
                        child: Row(
                          children: [
                            const SizedBox(width: 12),
                            Icon(
                              Icons.folder_open_outlined,
                              color: colors.primary,
                              size: 20,
                            ),
                            const SizedBox(width: 10),
                            Expanded(
                              child: Text(
                                title == null || title.isEmpty ? '我的项目' : title,
                                style: theme.textTheme.titleSmall,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                              ),
                            ),
                            const SizedBox(width: 8),
                            Icon(
                              Icons.chevron_right_rounded,
                              size: 17,
                              color: colors.onSurfaceVariant,
                            ),
                            const SizedBox(width: 8),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              if (box.maxHeight >= 180)
                Padding(
                  padding: const EdgeInsets.fromLTRB(18, 10, 12, 2),
                  child: Text(
                    '会话',
                    style: theme.textTheme.labelMedium?.copyWith(
                      color: colors.onSurfaceVariant,
                    ),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
              Expanded(
                key: const ValueKey('dock-sessions'),
                child: dock.widget.sessionRailBuilder!(
                  () => dock.place(DockStar.chat, DockPlacement.stage),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _DesktopHeader extends StatelessWidget {
  const _DesktopHeader({required this.dock, required this.canFold});
  final ZhuqueDockState dock;
  final bool canFold;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final selected = dock._selected;
    final hasTerminal = dock.widget.panes.containsKey(DockStar.terminal);
    final terminal = dock._root.leaves.contains(DockStar.terminal);
    return Material(
      color: colors.surfaceContainerLow.withValues(alpha: .66),
      child: DecoratedBox(
        decoration: BoxDecoration(
          border: Border(bottom: BorderSide(color: colors.outlineVariant)),
        ),
        child: Row(
          children: [
            if (canFold)
              IconButton(
                key: const ValueKey('dock-fold'),
                tooltip: dock._folded ? '展开项目与会话' : '收起项目与会话',
                icon: Icon(
                  dock._folded ? Icons.menu_rounded : Icons.menu_open_rounded,
                  size: 20,
                ),
                onPressed: dock._toggleShelf,
              )
            else
              const SizedBox(width: 16),
            Expanded(
              child: Text(
                '天玄',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: Theme.of(context).textTheme.titleMedium
                    ?.copyWith(fontWeight: FontWeight.w700, letterSpacing: 2),
              ),
            ),
            if (dock.widget.onTitleTap != null)
              ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 180),
                child: TextButton.icon(
                  key: const ValueKey('dock-project'),
                  onPressed: dock.widget.onTitleTap,
                  icon: const Icon(Icons.open_in_new_rounded, size: 16),
                  label: Text(
                    dock.widget.titleActionLabel ?? '原工作台',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
              ),
            if (hasTerminal && dock._main != DockStar.terminal)
              IconButton(
                key: const ValueKey('dock-terminal'),
                tooltip: terminal ? '收起终端' : '在下方打开终端',
                isSelected: terminal,
                icon: Icon(
                  Icons.terminal_rounded,
                  size: 20,
                  color: terminal ? colors.primary : null,
                ),
                onPressed: () => terminal
                    ? dock._dismiss(DockStar.terminal)
                    : dock.place(DockStar.terminal, DockPlacement.below),
              ),
            IconButton(
              key: const ValueKey('dock-capsule'),
              tooltip: '打开工具或调整布局',
              icon: const Icon(Icons.dashboard_customize_outlined, size: 20),
              onPressed: () => dock._sheet(true),
            ),
            if (dock.widget.panes.containsKey(DockStar.diagnostics))
              IconButton(
                key: const ValueKey('dock-diagnostics'),
                tooltip: DockStar.diagnostics.description,
                icon: Icon(
                  Icons.hub_outlined,
                  size: 20,
                  color: selected == DockStar.diagnostics
                      ? colors.primary
                      : null,
                ),
                onPressed: () => dock.open(DockStar.diagnostics),
              ),
            const SizedBox(width: 8),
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
  });
  final DockStar star;
  final bool selected;
  final VoidCallback? onTap;
  final bool bottom;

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
                  child: Column(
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
