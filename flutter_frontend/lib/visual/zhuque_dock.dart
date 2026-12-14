import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'zhuque_theme.dart';

export 'asterism_map.dart';
export 'zhuque_theme.dart';

part 'dock_geometry.dart';
part 'dock_stars.dart';
part 'dock_navigation.dart';
part 'dock_surface.dart';

/// The host's seven names and functional labels. Diagnostics is an instrument,
/// not an eighth star or an inferred system status.
enum DockStar {
  chat('天枢', '对话', Icons.chat_bubble_outline_rounded),
  workspace('天璇', '项目', Icons.folder_outlined),
  terminal('天玑', '终端', Icons.terminal_rounded),
  workflow('天权', '工作流', Icons.account_tree_outlined),
  git('玉衡', 'Git', Icons.fork_right_rounded),
  browser('开阳', '浏览器', Icons.language_rounded),
  settings('摇光', '设置', Icons.tune_rounded),
  diagnostics('二十八宿', '诊断', Icons.hub_outlined);

  const DockStar(this.star, this.label, this.icon);
  final String star;
  final String label;
  final IconData icon;
  String get description => '$label · $star';
  String get compact => switch (this) {
    DockStar.workflow => '流程',
    DockStar.browser => '浏览',
    _ => label,
  };
}

const _seven = [
  DockStar.chat,
  DockStar.workspace,
  DockStar.terminal,
  DockStar.workflow,
  DockStar.git,
  DockStar.browser,
  DockStar.settings,
];

/// Panes mount on first display, then stay offstage when hidden. Use
/// TickerMode.valuesOf(context).enabled to detach expensive native views or polling when
/// hidden. Controllers stay host-owned. Key project-scoped children by the
/// identity supplied by the engine when changing security contexts.
class ZhuqueDock extends StatefulWidget {
  const ZhuqueDock({
    super.key,
    required this.panes,
    this.title,
    this.titleActionLabel,
    this.onTitleTap,
    this.initialStar = DockStar.chat,
    this.initialPins = const [DockStar.terminal, DockStar.workspace],
    this.onSelected,
  });

  final Map<DockStar, Widget> panes;
  final String? title;
  final String? titleActionLabel;
  final VoidCallback? onTitleTap;
  final DockStar initialStar;

  /// Most recently pinned gets priority when not all panels fit.
  final List<DockStar> initialPins;
  final ValueChanged<DockStar>? onSelected;

  @override
  State<ZhuqueDock> createState() => ZhuqueDockState();
}

class ZhuqueDockState extends State<ZhuqueDock> {
  late DockStar _main;
  late DockStar _selected;
  late final Set<DockStar> _pins;
  bool? _showLabels;
  bool _solo = false;

  @override
  void initState() {
    super.initState();
    _main = _selected = widget.initialStar;
    _pins = widget.initialPins.toSet();
    if (_pins.contains(_selected) && widget.panes.containsKey(DockStar.chat)) {
      _main = DockStar.chat;
    }
    _reconcile();
  }

  @override
  void didUpdateWidget(ZhuqueDock oldWidget) {
    super.didUpdateWidget(oldWidget);
    _reconcile();
  }

  void _reconcile() {
    if (!widget.panes.containsKey(_main)) {
      _main = widget.panes.keys.firstOrNull ?? widget.initialStar;
    }
    if (!widget.panes.containsKey(_selected)) _selected = _main;
  }

  /// Navigate from a host action without building a second copy of a pane.
  void open(DockStar star) {
    if (!mounted || !widget.panes.containsKey(star)) return;
    setState(() {
      _selected = star;
      if (!_pins.contains(star)) _main = star;
    });
    widget.onSelected?.call(star);
  }

  void _pin(DockStar star) {
    if (!mounted || !widget.panes.containsKey(star)) return;
    setState(() {
      if (!_pins.remove(star)) {
        _pins.add(star);
        _solo = false;
      } else if (_selected == star) {
        _selected = _main;
      }
    });
  }

  Future<void> _sheet(bool wide) async {
    FocusScope.of(context).unfocus();
    final target = await showModalBottomSheet<DockStar>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      showDragHandle: true,
      builder: (sheetContext) => SafeArea(
        top: false,
        child: FractionallySizedBox(
          heightFactor: .86,
          child: StatefulBuilder(
            builder: (context, update) {
              if (!mounted) return const SizedBox.shrink();
              return ListView(
                key: const ValueKey('dock-sheet'),
                padding: const EdgeInsets.fromLTRB(12, 0, 12, 20),
                children: [
                  Padding(
                    padding: const EdgeInsets.fromLTRB(16, 0, 16, 12),
                    child: Text(
                      wide ? '固定窗格' : '北斗七星',
                      style: Theme.of(context).textTheme.titleLarge,
                    ),
                  ),
                  for (final star in DockStar.values)
                    ListTile(
                      key: ValueKey('dock-open-${star.name}'),
                      enabled: widget.panes.containsKey(star),
                      selected: star == _selected,
                      leading: Icon(star.icon),
                      title: Text(star.description),
                      subtitle: widget.panes.containsKey(star)
                          ? null
                          : const Text('未接'),
                      trailing: wide && widget.panes.containsKey(star)
                          ? _PinButton(
                              star: star,
                              pinned: _pins.contains(star),
                              onTap: () {
                                _pin(star);
                                update(() {});
                              },
                            )
                          : null,
                      onTap: () => Navigator.of(sheetContext).pop(star),
                    ),
                  if (wide)
                    const Padding(
                      padding: EdgeInsets.all(16),
                      child: Text('空间不足时优先显示当前窗格和最近固定的窗格，展开后自动恢复。'),
                    ),
                ],
              );
            },
          ),
        ),
      ),
    );
    if (target != null && mounted) open(target);
  }

  @override
  Widget build(BuildContext context) {
    final landscape =
        MediaQuery.orientationOf(context) == Orientation.landscape;
    return Scaffold(
      body: Stack(
        fit: StackFit.expand,
        children: [
          const ZhuqueSky(),
          SafeArea(
            child: LayoutBuilder(
              builder: (context, box) {
                // Do not reclassify a portrait tablet when the IME opens.
                final width = box.maxWidth;
                final height = box.maxHeight;
                final wide = width >= 600 && landscape;
                final labels = _showLabels ?? width >= 1080;
                final rail = !wide ? 0.0 : (labels ? 160.0 : 72.0);
                final top = height < 128 ? 0.0 : (height < 300 ? 48.0 : 64.0);
                final bottom = wide ? 12.0 : (height >= 300 ? 68.0 : 0.0);
                final inset = wide ? 12.0 : 0.0;
                final candidates = <DockStar>{
                  _selected,
                  if (wide && !_solo) ...[_main, ..._pins.toList().reversed],
                }.where(widget.panes.containsKey).toList();
                return Stack(
                  fit: StackFit.expand,
                  children: [
                    PositionedDirectional(
                      start: rail + inset,
                      end: inset,
                      top: top,
                      bottom: math.min(bottom, height - top),
                      child: _DockSurface(
                        panes: widget.panes,
                        candidates: candidates,
                        main: _main,
                        selected: _selected,
                        pins: _pins,
                        onPin: _pin,
                        onOpen: open,
                        wide: wide,
                        solo: _solo,
                        onSolo: () => setState(() => _solo = !_solo),
                      ),
                    ),
                    if (wide)
                      PositionedDirectional(
                        start: 0,
                        top: 0,
                        bottom: 0,
                        width: rail,
                        child: _StarRail(
                          labels: labels,
                          toggle: () => setState(() => _showLabels = !labels),
                          selected: _selected,
                          panes: widget.panes,
                          onOpen: open,
                        ),
                      ),
                    if (top != 0)
                      PositionedDirectional(
                        start: rail + inset,
                        end: inset,
                        top: 0,
                        height: top,
                        child: _DockHeader(
                          wide: wide,
                          selected: _selected,
                          title: widget.title,
                          titleAction:
                              widget.titleActionLabel ??
                              (widget.onTitleTap == null ? '选择项目' : '原工作台'),
                          onProject:
                              widget.onTitleTap ??
                              (widget.panes.containsKey(DockStar.workspace)
                                  ? () => open(DockStar.workspace)
                                  : null),
                          onSheet: () => _sheet(wide),
                          onDiagnostics:
                              widget.panes.containsKey(DockStar.diagnostics)
                              ? () => open(DockStar.diagnostics)
                              : null,
                        ),
                      ),
                    if (!wide && bottom > 0)
                      Positioned(
                        right: 0,
                        left: 0,
                        bottom: 0,
                        height: bottom,
                        child: _BottomOrbit(
                          selected: _selected,
                          panes: widget.panes,
                          onOpen: open,
                        ),
                      ),
                  ],
                );
              },
            ),
          ),
        ],
      ),
    );
  }
}
