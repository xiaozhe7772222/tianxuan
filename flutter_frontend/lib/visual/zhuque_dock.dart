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

enum DockPlacement { stage, leading, trailing, above, below }

typedef _Snapshot = ({
  _Node root,
  DockStar main,
  DockStar selected,
  bool folded,
});
typedef _Choice = (DockStar, DockPlacement?);

/// A controller-owned surface can move across arbitrary splits without changing
/// its element ancestry. Only the session catalog is a separate, optional view.
class ZhuqueDock extends StatefulWidget {
  const ZhuqueDock({
    super.key,
    required this.panes,
    this.title,
    this.titleActionLabel,
    this.onTitleTap,
    this.initialStar = DockStar.chat,
    this.initialPins = const [],
    this.sessionRailBuilder,
    this.onSelected,
  });
  final Map<DockStar, Widget> panes;
  final String? title;
  final String? titleActionLabel;
  final VoidCallback? onTitleTap;
  final DockStar initialStar;
  final List<DockStar> initialPins;
  final Widget Function(VoidCallback openChat)? sessionRailBuilder;
  final ValueChanged<DockStar>? onSelected;

  static bool sessionsVisibleOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<_Sessions>()?.visible ?? false;

  @override
  State<ZhuqueDock> createState() => ZhuqueDockState();
}

class _Sessions extends InheritedWidget {
  const _Sessions({required this.visible, required super.child});
  final bool visible;
  @override
  bool updateShouldNotify(_Sessions oldWidget) => visible != oldWidget.visible;
}

class ZhuqueDockState extends State<ZhuqueDock> {
  late DockStar _main;
  late DockStar _selected;
  late _Node _root;
  _Snapshot? _returnTo;
  int _nextId = 0;
  bool _folded = false;
  bool _sessionsVisited = false;
  final _drag = ValueNotifier<DockStar?>(null);

  @override
  void initState() {
    super.initState();
    _main = _selected = widget.initialStar;
    _root = _Page(_main);
    _reconcile();
    for (final star in widget.initialPins.toSet()) {
      if (star == _main || !widget.panes.containsKey(star)) continue;
      _insert(star, _main, switch (star) {
        DockStar.workspace => DockPlacement.leading,
        DockStar.terminal => DockPlacement.below,
        _ => DockPlacement.trailing,
      });
    }
  }

  @override
  void dispose() {
    _drag.dispose();
    super.dispose();
  }

  @override
  void didUpdateWidget(ZhuqueDock oldWidget) {
    super.didUpdateWidget(oldWidget);
    _reconcile();
  }

  void _reconcile() {
    _Node? next = _root;
    for (final star in _root.leaves) {
      if (!widget.panes.containsKey(star)) next = next?.without(star);
    }
    _root = next ?? _Page(widget.panes.keys.firstOrNull ?? widget.initialStar);
    if (!_root.leaves.contains(_main)) _main = _root.leaves.first;
    if (!_root.leaves.contains(_selected)) _selected = _main;
  }

  /// Clicking an open tool focuses its existing surface. A new tool takes the
  /// main stage, leaving unrelated splits in place.
  void open(DockStar star) {
    if (!mounted || !widget.panes.containsKey(star)) return;
    if (!_root.leaves.contains(star)) {
      place(star, DockPlacement.stage);
    } else if (_selected != star) {
      setState(() => _selected = star);
      widget.onSelected?.call(star);
    }
  }

  DockStar? _partner(DockStar star) => <DockStar>{
    _main,
    ..._root.leaves,
    if (_returnTo != null) _returnTo!.main,
    DockStar.chat,
    DockStar.workspace,
    ...widget.panes.keys,
  }.where((s) => s != star && widget.panes.containsKey(s)).firstOrNull;

  void _insert(DockStar star, DockStar anchor, DockPlacement edge) {
    final first = edge == DockPlacement.leading || edge == DockPlacement.above;
    final vertical = edge == DockPlacement.above || edge == DockPlacement.below;
    final fraction = first ? .38 : (vertical ? .66 : .62);
    final primary = _Page(anchor), secondary = _Page(star);
    _root = _root.mapPages(
      (s) => s != anchor
          ? _Page(s)
          : _Split(
              _nextId++,
              vertical ? Axis.vertical : Axis.horizontal,
              first ? secondary : primary,
              first ? primary : secondary,
              fraction,
              fraction,
            ),
    );
  }

  /// Dragging onto an edge splits that specific pane. Dropping in the middle
  /// swaps contents instead of creating a second copy of either widget.
  void place(DockStar star, DockPlacement edge, {DockStar? target}) {
    if (!mounted || !widget.panes.containsKey(star)) return;
    final anchor = target ?? _main;
    if (!_root.leaves.contains(anchor)) return;
    if (edge != DockPlacement.stage && _partner(star) == null) return;
    setState(() {
      if (edge == DockPlacement.stage) {
        _root = _root.mapPages(
          (s) => _Page(
            s == anchor
                ? star
                : s == star
                ? anchor
                : s,
          ),
        );
        if (_main == anchor)
          _main = star;
        else if (_main == star)
          _main = anchor;
      } else {
        final other = anchor == star ? _partner(star)! : anchor;
        _root = _root.without(star) ?? _Page(other);
        if (_main == star) _main = other;
        _insert(star, other, edge);
      }
      _selected = star;
      assert(_root.leaves.toSet().length == _root.leaves.length);
    });
    widget.onSelected?.call(star);
  }

  void _dismiss(DockStar star) {
    final next = _root.without(star);
    if (next == null) return;
    setState(() {
      _root = next;
      if (star == _main) _main = next.leaves.first;
      if (star == _selected) _selected = _main;
    });
    widget.onSelected?.call(_selected);
  }

  /// Maximize saves only the split model. Pairing in this mode is temporary:
  /// restore always returns to the original ratios, selection and sidebar.
  void maximize(DockStar star) {
    if (!mounted || !widget.panes.containsKey(star)) return;
    setState(() {
      _returnTo ??= (
        root: _root,
        main: _main,
        selected: _selected,
        folded: _folded,
      );
      _main = _selected = star;
      _root = _Page(star);
    });
    widget.onSelected?.call(star);
  }

  void restore() {
    final prior = _returnTo;
    if (!mounted || prior == null) return;
    setState(() {
      _root = prior.root;
      _main = prior.main;
      _selected = prior.selected;
      _folded = prior.folded;
      _returnTo = null;
      _reconcile();
    });
    widget.onSelected?.call(_selected);
  }

  void _toggleShelf() => setState(() => _folded = !_folded);

  void _resize(_Grip grip, double? delta) =>
      setState(() => _root = _root.adjust(grip, delta));

  Future<void> _sheet(bool wide) async {
    FocusScope.of(context).unfocus();
    final choice = await showModalBottomSheet<_Choice>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      showDragHandle: true,
      builder: (sheet) => SafeArea(
        top: false,
        child: FractionallySizedBox(
          heightFactor: .86,
          child: ListView(
            key: const ValueKey('dock-sheet'),
            padding: const EdgeInsets.fromLTRB(12, 0, 12, 20),
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 12),
                child: Text(
                  wide ? '打开工具' : '北斗七星',
                  style: Theme.of(sheet).textTheme.titleLarge,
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
                  trailing:
                      wide &&
                          widget.panes.containsKey(star) &&
                          widget.panes.length > 1
                      ? _PlacementMenu(
                          star: star,
                          onSelect: (edge) {
                            if (sheet.mounted)
                              Navigator.of(sheet).pop((star, edge));
                          },
                        )
                      : null,
                  onTap: () => Navigator.of(sheet).pop((star, null)),
                ),
            ],
          ),
        ),
      ),
    );
    if (!mounted || choice == null) return;
    final (star, edge) = choice;
    if (edge == null) {
      open(star);
    } else {
      place(star, edge);
    }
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
                final wide = box.maxWidth >= 600 && landscape;
                final focused = wide && _returnTo != null;
                final desktop = wide && !focused;
                final rail = desktop ? 56.0 : 0.0;
                const shelf = 252.0;
                final canFold =
                    desktop &&
                    widget.sessionRailBuilder != null &&
                    box.maxWidth >=
                        rail +
                            shelf +
                            _Frame(_main, false).minimum(_root).width;
                final sessions = canFold && !_folded;
                _sessionsVisited |= sessions;
                final height = box.maxHeight;
                final top = focused || height < 128
                    ? 0.0
                    : (wide || height < 300 ? 48.0 : 64.0);
                final bottom = !wide && height >= 300 ? 68.0 : 0.0;
                return _Sessions(
                  visible: sessions,
                  child: Stack(
                    fit: StackFit.expand,
                    children: [
                      PositionedDirectional(
                        start: rail + (sessions ? shelf : 0),
                        end: 0,
                        top: top,
                        bottom: bottom,
                        child: _DockSurface(dock: this, wide: wide),
                      ),
                      if (_sessionsVisited && widget.sessionRailBuilder != null)
                        PositionedDirectional(
                          key: const ValueKey('dock-catalog'),
                          start: rail,
                          width: shelf,
                          top: top,
                          bottom: 0,
                          child: Offstage(
                            offstage: !sessions,
                            child: TickerMode(
                              enabled: sessions,
                              child: ExcludeFocus(
                                excluding: !sessions,
                                child: _ProjectShelf(dock: this),
                              ),
                            ),
                          ),
                        ),
                      if (desktop)
                        PositionedDirectional(
                          start: 0,
                          top: 0,
                          bottom: 0,
                          width: rail,
                          child: _ActivityStrip(dock: this),
                        ),
                      if (top != 0)
                        PositionedDirectional(
                          start: rail,
                          end: 0,
                          top: 0,
                          height: top,
                          child: wide
                              ? _DesktopHeader(dock: this, canFold: canFold)
                              : _DockHeader(
                                  wide: false,
                                  selected: _selected,
                                  title: widget.title,
                                  titleAction:
                                      widget.titleActionLabel ??
                                      (widget.onTitleTap == null
                                          ? '选择项目'
                                          : '原工作台'),
                                  onProject:
                                      widget.onTitleTap ??
                                      (widget.panes.containsKey(
                                            DockStar.workspace,
                                          )
                                          ? () => open(DockStar.workspace)
                                          : null),
                                  onSheet: () => _sheet(false),
                                  onDiagnostics:
                                      widget.panes.containsKey(
                                        DockStar.diagnostics,
                                      )
                                      ? () => open(DockStar.diagnostics)
                                      : null,
                                ),
                        ),
                      if (bottom > 0)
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
                  ),
                );
              },
            ),
          ),
        ],
      ),
    );
  }
}
