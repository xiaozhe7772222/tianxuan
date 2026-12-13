import 'dart:async';
import 'dart:ui' show SemanticsRole;

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';

import 'draft_comparison.dart';
import 'file_matches.dart';
import 'runtime_capabilities.dart';
import 'source_lines.dart';
import 'syntax_editing.dart';
import 'workspace.dart';

part 'workspace_views.dart';
part 'quick_open.dart';
part 'in_file_search.dart';
part 'line_navigation.dart';
part 'save_prompt.dart';
part 'runtime_status.dart';
part 'draft_panel.dart';
part 'editor_viewport.dart';

/// Host-owned runtime sessions outlive their surface widgets. The shell never
/// invents a process, a provider, browser history or repository state.
typedef IdeSurfaceBuilder = Widget Function(BuildContext, IdeSession);

@immutable
class IdeSession {
  const IdeSession({
    required this.project,
    required this.path,
    required this.visible,
  });
  final String project;
  final String? path;
  final bool visible;
}

@immutable
class IdeSurfaces {
  const IdeSurfaces({
    this.chat,
    this.terminal,
    this.browser,
    this.diff,
    this.browserBack,
  });

  final IdeSurfaceBuilder? chat;
  final IdeSurfaceBuilder? terminal;
  final IdeSurfaceBuilder? browser;
  final IdeSurfaceBuilder? diff;

  /// Returns true when browser history, rather than the shell, consumed back.
  final FutureOr<bool> Function()? browserBack;
}

enum IdePanel {
  files('文件', Icons.folder_outlined),
  editor('编辑', Icons.code_rounded),
  draft('草稿对比', Icons.compare_arrows_rounded),
  chat('对话', Icons.chat_bubble_outline_rounded),
  terminal('终端', Icons.terminal_rounded),
  browser('浏览器', Icons.language_rounded),
  diff('变更', Icons.difference_outlined);

  const IdePanel(this.label, this.icon);
  final String label;
  final IconData icon;
  bool get isTool => this != files && this != editor;
}

const _ink = Color(0xff23262b);
const _muted = Color(0xff5e6571);
const _side = Color(0xfff7f8fa);
const _border = Color(0xffe4e6ea);
const _active = Color(0xffe6edf6);
const _accent = Color(0xff275483);

/// Host owns and disposes the controller. The optional builders are lazy and
/// stay mounted while hidden; use IdeSession.visible to pause native rendering.
class IdeShell extends StatelessWidget {
  const IdeShell({
    super.key,
    required this.controller,
    this.surfaces = const IdeSurfaces(),
    this.runtime,
    this.onExit,
  });
  final WorkspaceController controller;
  final IdeSurfaces surfaces;
  final IdeRuntimeStatus? runtime;
  final VoidCallback? onExit;

  @override
  Widget build(BuildContext context) {
    return Theme(
      data: ThemeData(
        useMaterial3: true,
        brightness: Brightness.light,
        colorScheme: ColorScheme.fromSeed(
          seedColor: _accent,
          brightness: Brightness.light,
          surface: Colors.white,
        ),
        scaffoldBackgroundColor: Colors.white,
        dividerColor: _border,
        iconTheme: const IconThemeData(color: _muted, size: 20),
        splashFactory: NoSplash.splashFactory,
      ),
      child: _Workbench(key: ObjectKey(controller), host: this),
    );
  }
}

/// Keep keyboard hints on IDE controls, not on injected native surfaces.
class _IdeHints extends StatelessWidget {
  const _IdeHints(this.child);
  final Widget child;
  @override
  Widget build(BuildContext context) => TooltipTheme(
    data: TooltipTheme.of(context).copyWith(showOnFocus: true),
    child: child,
  );
}

class _Workbench extends StatefulWidget {
  const _Workbench({super.key, required this.host});
  final IdeShell host;

  @override
  State<_Workbench> createState() => _WorkbenchState();
}

enum _Decision { save, discard, restore }

// PopScope updates its notifier on a widget rebuild. A first edit can arrive
// and a framework Back can be dispatched before then. Register the same kind
// of route entry directly so the decision tracks the synchronous model.
class _WorkbenchBack extends PopEntry<Object?> {
  _WorkbenchBack(this._handle);
  final Future<void> Function() _handle;
  @override
  final ValueNotifier<bool> canPopNotifier = ValueNotifier<bool>(true);
  ModalRoute<dynamic>? _route;

  void attach(ModalRoute<dynamic>? next) {
    if (identical(next, _route)) return;
    _route?.unregisterPopEntry(this);
    _route = next;
    _route?.registerPopEntry(this);
  }

  @override
  void onPopInvokedWithResult(bool didPop, Object? result) {
    // Another pop entry may have vetoed a clean route. Do not override it.
    if (!didPop && !canPopNotifier.value && _route?.isCurrent == true) {
      unawaited(_handle());
    }
  }

  void dispose() {
    attach(null);
    canPopNotifier.dispose();
  }
}

class _WorkbenchState extends State<_Workbench> {
  WorkspaceController get work => widget.host.controller;
  IdeSurfaces get surfaces => widget.host.surfaces;

  final _visited = <IdePanel>{};
  late IdePanel _selected;
  bool _closing = false;
  _DraftReview? _review;
  bool _finderVisible = false;
  ModalRoute<dynamic>? _finderRoute;
  DialogRoute<void>? _runtimeRoute;
  late _RuntimeMonitor _runtime;

  IdeRuntimeStatus? get _source {
    final binding = widget.host.runtime;
    return identical(binding?.owner, work) ? binding : null;
  }

  final _area = FocusScopeNode(debugLabel: 'IDE shortcuts');
  final _editorFocus = FocusNode(debugLabel: 'IDE editor');
  final _tools = ScrollController(keepScrollOffset: false);
  final _search = _InFileSearch();
  final _lines = _LineGuide();
  final _syntax = SyntaxSession();
  late _EditorActivation _activation = _EditorActivation(work);
  late _DirectoryActivation _listing = _DirectoryActivation(work);
  bool _tree = true;
  late final _backEntry = _WorkbenchBack(_back);

  void _syncBack() {
    final intercept =
        _search.active ||
        widget.host.onExit != null ||
        work.hasUnsaved ||
        _selected.isTool ||
        (_selected == IdePanel.files && work.directory.isNotEmpty);
    _backEntry.canPopNotifier.value = !intercept;
  }

  void _setNavigation(VoidCallback update) {
    setState(update);
    _syncBack();
  }

  Map<IdePanel, IdeSurfaceBuilder> get _builders => {
    if (work.current?.ready == true || _selected == IdePanel.draft)
      IdePanel.draft: (_, session) =>
          _DraftPanel(buffer: work.current, visible: session.visible),
    if (surfaces.chat != null) IdePanel.chat: surfaces.chat!,
    if (surfaces.terminal != null) IdePanel.terminal: surfaces.terminal!,
    if (surfaces.browser != null) IdePanel.browser: surfaces.browser!,
    if (surfaces.diff != null) IdePanel.diff: surfaces.diff!,
  };

  @override
  void initState() {
    super.initState();
    _runtime = _RuntimeMonitor(_source);
    work.addListener(_workspaceChanged);
    _followEditor();
    _selected = work.current == null ? IdePanel.files : IdePanel.editor;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && !work.hasListed) unawaited(work.refresh());
    });
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _syncBack();
    _backEntry.attach(ModalRoute.of(context));
  }

  @override
  void didUpdateWidget(_Workbench oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(_source, _runtime.source)) {
      _dismissRuntime();
      _runtime.dispose();
      _runtime = _RuntimeMonitor(_source);
    }
    if (_selected.isTool && !_builders.containsKey(_selected)) {
      _selected = IdePanel.editor;
    }
    _syncBack();
  }

  @override
  void dispose() {
    _backEntry.dispose();
    // A parent can replace its registered project while this modal is open.
    // Remove only this workbench's dialog, never a newer route above it.
    final route = _finderRoute;
    if (route != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (route.isActive) route.navigator?.removeRoute(route);
      });
    }
    _activation.retire();
    _listing.retire();
    work.removeListener(_workspaceChanged);
    _syntax.dispose();
    _lines.dispose();
    _search.dispose();
    _review?.cancel();
    _dismissRuntime();
    _runtime.dispose();
    _area.dispose();
    _tools.dispose();
    _editorFocus.dispose();
    super.dispose();
  }

  void _dismissRuntime() {
    final route = _runtimeRoute;
    if (route == null) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (route.isActive) route.navigator?.removeRoute(route);
    });
  }

  Future<void> _inspectRuntime() async {
    if (_closing || _finderVisible || _runtimeRoute != null) return;
    final nav = Navigator.of(context, rootNavigator: true);
    final monitor = _runtime;
    final project = work.project;
    final route = DialogRoute<void>(
      context: context,
      themes: InheritedTheme.capture(from: context, to: nav.context),
      builder: (_) =>
          _IdeHints(_RuntimeInspector(monitor: monitor, project: project)),
    );
    _runtimeRoute = route;
    try {
      await nav.push(route);
    } finally {
      if (identical(_runtimeRoute, route)) _runtimeRoute = null;
    }
  }

  void _followEditor() {
    // Invalidate commands now, not when the next frame is rendered.
    if (!_activation.current) {
      _activation.retire();
      _activation = _EditorActivation(work);
    }
    final current = work.current;
    _lines.follow(current);
    _syntax.follow(current != null && current.ready ? current.text : null);
  }

  void _workspaceChanged() {
    // Each listing can disappear and return between two rendered frames.
    if (!_listing.current) {
      _listing.retire();
      _listing = _DirectoryActivation(work);
    }
    if (_search.active && !_search.owns(work.current)) _search.stop();
    _syncBack();
    _followEditor();
  }

  void _goToLine({bool keyboard = false}) {
    if (_closing || _finderVisible || _runtimeRoute != null || _lines.showing)
      return;
    final composing = work.current?.text.value.composing;
    if (composing == null || (composing.isValid && !composing.isCollapsed))
      return;
    if (_search.active) _setNavigation(_search.stop);
    unawaited(
      _lines.jump(
        context,
        _editorFocus,
        keyboard: keyboard,
        revealEditor: () {
          if (mounted && _selected.isTool) _select(IdePanel.editor);
        },
      ),
    );
  }

  void _findInFile() {
    final buffer = work.current;
    if (buffer == null ||
        !buffer.ready ||
        _closing ||
        _finderVisible ||
        _runtimeRoute != null)
      return;
    final composing = buffer.text.value.composing;
    if (composing.isValid && !composing.isCollapsed) return;
    _setNavigation(
      () => _search.start(buffer, returnToEditor: _editorFocus.hasFocus),
    );
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && _search.owns(buffer) && _search.input.canRequestFocus) {
        _search.input.requestFocus();
      }
    });
  }

  void _finishSearch() {
    if (!_search.active) return;
    final buffer = work.current;
    final selection = _search.range(buffer);
    final restore = _search.restoreFocus && _search.owns(buffer);
    _setNavigation(_search.stop);
    if (buffer != null && selection != null) {
      final composing = buffer.text.value.composing;
      if (!composing.isValid || composing.isCollapsed)
        buffer.text.selection = selection;
    }
    if (restore && _editorFocus.canRequestFocus) _editorFocus.requestFocus();
  }

  KeyEventResult _shortcuts(_EditorActivation rendered, KeyEvent event) {
    if (_selected.isTool &&
        _selected != IdePanel.draft &&
        !_editorFocus.hasFocus &&
        !_search.input.hasFocus) {
      return KeyEventResult.ignored;
    }
    final composing = work.current?.text.value.composing;
    if (_editorFocus.hasFocus &&
        composing != null &&
        composing.isValid &&
        !composing.isCollapsed)
      return KeyEventResult.ignored;
    if (_search.input.hasFocus && _search.composing)
      return KeyEventResult.ignored;
    final keys = HardwareKeyboard.instance;
    final inFile = event.logicalKey == LogicalKeyboardKey.keyF;
    final line = event.logicalKey == LogicalKeyboardKey.keyG;
    if ((!inFile && !line && event.logicalKey != LogicalKeyboardKey.keyP) ||
        (!keys.isControlPressed && !keys.isMetaPressed) ||
        keys.isShiftPressed ||
        keys.isAltPressed) {
      return KeyEventResult.ignored;
    }
    if (inFile || line) {
      if (!rendered.current) return KeyEventResult.handled;
      if (line && _search.active) return KeyEventResult.ignored;
      if ((_selected != IdePanel.editor &&
              !_editorFocus.hasFocus &&
              !_search.input.hasFocus) ||
          work.current?.ready != true)
        return KeyEventResult.ignored;
      if (event is KeyDownEvent) {
        if (line) {
          _goToLine(keyboard: true);
        } else {
          _findInFile();
        }
      }
    } else if (event is KeyDownEvent) {
      unawaited(_findFile(rendered));
    }
    return KeyEventResult.handled;
  }

  Future<void> _findFile(_EditorActivation rendered) async {
    if (_closing || _finderVisible || _runtimeRoute != null) return;
    _finderVisible = true;
    final owner = work;
    final _Pick? selection;
    try {
      selection = await showDialog<_Pick>(
        context: context,
        builder: (dialog) {
          _finderRoute = ModalRoute.of(dialog);
          return _IdeHints(_QuickOpen(owner));
        },
      );
    } finally {
      _finderRoute = null;
      _finderVisible = false;
    }
    if (!mounted) return;
    // Navigator can restore the shared editor node, even when a nested
    // search had focus. The painted activation can expire before the picker
    // opens or while it is visible. An explicit keyboard pick refocuses below.
    if (!rendered.current) _editorFocus.unfocus();
    if (selection == null) return;
    final target = selection.entry;
    final existing = target.tab;
    if (existing != null && !work.tabs.contains(existing)) return;
    _select(IdePanel.editor);
    final EditorBuffer? opened;
    if (existing != null) {
      work.select(existing);
      opened = existing;
    } else {
      final slash = target.path.lastIndexOf('/');
      final folder = slash < 0 ? '' : target.path.substring(0, slash);
      if (folder != work.directory) unawaited(work.browse(folder));
      final request = work.open(target.path);
      opened = work.current;
      await request;
    }
    if (selection.keyboard) _focusAfterOpen(opened);
  }

  void _focusAfterOpen(EditorBuffer? requested) {
    if (!mounted || requested == null || !requested.ready) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted ||
          _finderVisible ||
          _runtimeRoute != null ||
          _selected != IdePanel.editor ||
          !identical(work.current, requested) ||
          !_editorFocus.canRequestFocus ||
          _editorFocus.context == null ||
          ModalRoute.of(context)?.isCurrent == false)
        return;
      // A late file read must not take focus back from the user's next target.
      if (_area.hasPrimaryFocus || _editorFocus.hasFocus) {
        _editorFocus.requestFocus();
      }
    });
    WidgetsBinding.instance.ensureVisualUpdate();
  }

  void _select(IdePanel panel) {
    _search.stop();
    _area.focusedChild?.unfocus();
    _setNavigation(() {
      _selected = panel;
      if (panel == IdePanel.files) _tree = true;
      if (panel.isTool) _visited.add(panel);
    });
  }

  Future<void> _open(String path, {bool keyboard = false}) async {
    _select(IdePanel.editor);
    final load = work.open(path);
    final target = work.current;
    await load;
    if (keyboard) _focusAfterOpen(target);
  }

  Future<bool> _resolve(EditorBuffer buffer) async {
    if (buffer.saving) return false;
    if (!buffer.dirty) return work.close(buffer);
    return _confirm(_DraftReview(work, buffer));
  }

  Future<void> _restore(EditorBuffer buffer) async {
    // The compact action may outlive the tab that opened its menu.
    if (!mounted ||
        _closing ||
        _finderVisible ||
        _runtimeRoute != null ||
        _lines.showing ||
        _search.active ||
        !identical(work.current, buffer) ||
        !_canRestore(buffer))
      return;
    _closing = true;
    try {
      await _confirm(_DraftReview(work, buffer, restoreOnly: true));
    } finally {
      _closing = false;
    }
  }

  Future<bool> _confirm(_DraftReview review) async {
    _review = review;
    try {
      return await review.resolve(context);
    } finally {
      if (identical(_review, review)) _review = null;
    }
  }

  Future<void> _closeTab(EditorBuffer buffer) async {
    if (_closing) return;
    _closing = true;
    try {
      if (await _resolve(buffer) && mounted && work.current == null) {
        _select(IdePanel.files);
      }
    } finally {
      _closing = false;
    }
  }

  Future<void> _back() async {
    if (_closing) return;
    if (_search.active) {
      _finishSearch();
      return;
    }
    _closing = true;
    try {
      if (_selected == IdePanel.browser && surfaces.browserBack != null) {
        final consumed = await surfaces.browserBack!();
        if (consumed || !mounted || _selected != IdePanel.browser) return;
      }
      if (_selected.isTool) {
        _select(work.current == null ? IdePanel.files : IdePanel.editor);
        return;
      }
      if (_selected == IdePanel.files && work.directory.isNotEmpty) {
        await work.up();
        return;
      }
      if (work.writing) return;
      final pending = work.tabs.where((b) => b.dirty).toList();
      for (final buffer in pending) {
        // Leave the live editor as the dialog's return target. An unfocused
        // field must stay unfocused on cancel, especially on touch screens.
        final sameEditor =
            _selected == IdePanel.editor && identical(work.current, buffer);
        work.select(buffer);
        if (!sameEditor) _select(IdePanel.editor);
        if (!await _resolve(buffer) || !mounted) return;
      }
      if (work.hasUnsaved) return;
      if (widget.host.onExit != null) {
        widget.host.onExit!();
      } else {
        // Recheck after the frame in case a new draft appeared while closing.
        await WidgetsBinding.instance.endOfFrame;
        if (mounted && !work.hasUnsaved) {
          await Navigator.of(context).maybePop();
        }
      }
    } finally {
      _closing = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: work,
      builder: (context, _) {
        final rendered = _activation;
        return FocusScope(
          node: _area,
          autofocus: true,
          onKeyEvent: (_, event) => _shortcuts(rendered, event),
          child: _IdeHints(
            Scaffold(
              body: SafeArea(child: LayoutBuilder(builder: _layout)),
            ),
          ),
        );
      },
    );
  }

  Widget _layout(BuildContext context, BoxConstraints bounds) {
    final width = bounds.maxWidth;
    final wide = width >= 840;
    final compact = width < 600;
    final short = bounds.maxHeight < 280;
    final panels = [IdePanel.files, IdePanel.editor, ..._builders.keys];
    final showBack =
        widget.host.onExit != null ||
        Navigator.canPop(context) ||
        _selected.isTool ||
        (_selected == IdePanel.files && work.directory.isNotEmpty);
    final rail = !compact && !wide;
    final tree = wide && _tree;
    // A parent Scaffold can consume the MediaQuery insets while resizing its
    // body. Also check this exact Flutter view, not a global display or device.
    final imeVisible =
        MediaQuery.viewInsetsOf(context).bottom > 0 ||
        View.of(context).viewInsets.bottom > 0;
    final menu = compact && (short || imeVisible);
    // Reserve the project name and 48dp actions before showing optional text.
    final topTools = wide && panels.length > 2 ? panels.length - 1 : 0;
    final reserved = (showBack ? 48 : 16) + (wide ? 48 : 0) + 27 + 48 + 8;
    final budget = width - reserved - 110;
    final normalText = MediaQuery.textScalerOf(context).scale(13) <= 17;
    final toolLabels = normalText && budget >= topTools * 94 + 48;
    final runtimeLabel =
        !compact && normalText && budget >= topTools * 94 + 142;

    // Two 48dp rows, two dividers and one usable line of editing space.
    // Move project actions to a scrollable side strip before the second row
    // squeezes out the document. Use the actual post-inset height.
    final narrowHeight = bounds.maxHeight < 146;
    final navigation = <Widget>[
      if (showBack)
        IconButton(
          tooltip: '返回',
          onPressed: _back,
          icon: const Icon(Icons.arrow_back_rounded),
        )
      else if (!narrowHeight)
        const SizedBox(width: 16),
      if (wide)
        IconButton(
          tooltip: tree ? '收起文件栏' : '展开文件栏',
          onPressed: () => setState(() => _tree = !_tree),
          icon: const Icon(Icons.view_sidebar_outlined),
        ),
    ];
    final rendered = _activation;
    final commands = <Widget>[
      IconButton(
        key: const ValueKey('ide.find'),
        tooltip: '快速打开（Ctrl+P / ⌘P）',
        onPressed: () => _findFile(rendered),
        icon: const Icon(Icons.search_rounded),
      ),
      _RuntimeButton(
        monitor: _runtime,
        label: !narrowHeight && runtimeLabel,
        onPressed: _inspectRuntime,
      ),
    ];
    return Column(
      children: [
        if (!narrowHeight) ...[
          SizedBox(
            height: 48,
            child: Row(
              children: [
                ...navigation,
                const Icon(Icons.folder_open_rounded, size: 19, color: _accent),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    work.project,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      color: _ink,
                      fontSize: 15,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
                ...commands,
                if (topTools != 0)
                  for (final panel in panels.skip(1))
                    SizedBox(
                      width: toolLabels ? 94 : 48,
                      child: _action(panel, label: toolLabels),
                    ),
                if (menu)
                  PopupMenuButton<IdePanel>(
                    tooltip: '切换面板',
                    initialValue: _selected,
                    onSelected: _select,
                    itemBuilder: (_) => [
                      for (final p in panels)
                        PopupMenuItem(value: p, child: Text(p.label)),
                    ],
                  ),
                const SizedBox(width: 8),
              ],
            ),
          ),
          const Divider(height: 1, thickness: 1, color: _border),
        ],
        Expanded(
          key: const ValueKey('ide.workArea'),
          child: Row(
            children: [
              if (narrowHeight)
                SizedBox(
                  width: 48,
                  child: ColoredBox(
                    color: _side,
                    child: Semantics(
                      container: true,
                      label: work.project + '，上下滚动选择工作区工具',
                      child: Scrollbar(
                        controller: _tools,
                        thumbVisibility: true,
                        child: SingleChildScrollView(
                          key: const ValueKey('ide.shortTools'),
                          controller: _tools,
                          child: Column(
                            children: [
                              ...commands,
                              ...navigation,
                              for (final panel in panels)
                                SizedBox(height: 48, child: _action(panel)),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                )
              else if (rail)
                SizedBox(
                  width: 88,
                  child: ColoredBox(
                    color: _side,
                    child: ListView(
                      padding: const EdgeInsets.symmetric(
                        vertical: 8,
                        horizontal: 8,
                      ),
                      children: [
                        for (final panel in panels)
                          _action(panel, stacked: true),
                      ],
                    ),
                  ),
                ),
              Expanded(
                key: const ValueKey('ide.body'),
                child: LayoutBuilder(
                  builder: (_, box) =>
                      _panes(box.biggest, wide, tree, narrowHeight),
                ),
              ),
            ],
          ),
        ),
        if (compact && !menu) ...[
          const Divider(height: 1, thickness: 1, color: _border),
          SizedBox(
            height: 52,
            child: Row(
              children: [
                for (final panel in panels)
                  Expanded(
                    child: _action(panel, label: width >= panels.length * 100),
                  ),
              ],
            ),
          ),
        ],
      ],
    );
  }

  Widget _action(IdePanel panel, {bool label = false, bool stacked = false}) {
    final selected = _selected == panel;
    final color = selected ? _accent : _muted;
    final icon = Icon(panel.icon, size: 20, color: color);
    final text = Text(
      panel.label,
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: TextStyle(color: color, fontSize: 13, fontWeight: FontWeight.w500),
    );
    return Semantics(
      button: true,
      selected: selected,
      label: panel.label,
      excludeSemantics: true,
      onTap: () => _select(panel),
      child: Tooltip(
        message: panel.label,
        child: Material(
          color: selected ? _active : Colors.transparent,
          borderRadius: BorderRadius.circular(9),
          child: InkWell(
            key: ValueKey('ide.panel.' + panel.name),
            onTap: () => _select(panel),
            borderRadius: BorderRadius.circular(9),
            child: SizedBox(
              width: label ? 94 : null,
              height: stacked ? 66 : 44,
              child: stacked
                  ? Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        icon,
                        const SizedBox(height: 3),
                        Flexible(child: text),
                      ],
                    )
                  : Row(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        icon,
                        if (label) ...[
                          const SizedBox(width: 6),
                          Flexible(child: text),
                        ],
                      ],
                    ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _panes(Size size, bool wide, bool tree, bool narrowHeight) {
    final width = size.width;
    // In short mode the rail borrows from the tree, not the editor/tool
    // split. Below two touch rows, share transitional space with content.
    final left = tree ? (narrowHeight ? 192.0 : 240.0) : 0.0;
    final headerHeight = (size.height / 2).clamp(0.0, 48.0);
    final available = width - left;
    final split = wide && _selected.isTool && available >= 720;
    final right = split ? (available * .40).clamp(360.0, 480.0) : 0.0;
    final showFiles = tree || (!wide && _selected == IdePanel.files);
    final showEditor =
        split ||
        _selected == IdePanel.editor ||
        (wide && _selected == IdePanel.files);
    final surfaces = _builders;
    final editorWidth = available - right;
    return Stack(
      fit: StackFit.expand,
      children: [
        _pane(
          IdePanel.files,
          showFiles,
          0,
          tree ? left : width,
          _Files(listing: _listing, onOpen: _open, headerHeight: headerHeight),
        ),
        _pane(
          IdePanel.editor,
          showEditor,
          left,
          editorWidth,
          _Editor(
            activation: _activation,
            listing: _listing,
            search: _search,
            lines: _lines,
            goToLine: _goToLine,
            findInFile: _findInFile,
            closeFind: _finishSearch,
            headerHeight: headerHeight,
            editorFocus: _editorFocus,
            onClose: _closeTab,
            onRestore: _restore,
            treeVisible: tree,
            onOpen: _open,
            onFiles: () => _select(IdePanel.files),
          ),
        ),
        for (final entry in surfaces.entries)
          if (_visited.contains(entry.key))
            _pane(
              entry.key,
              entry.key == _selected,
              split ? width - right : left,
              split ? right : available,
              DecoratedBox(
                decoration: BoxDecoration(
                  border: split
                      ? const Border(left: BorderSide(color: _border))
                      : null,
                ),
                child: Builder(
                  builder: (context) => entry.value(
                    context,
                    IdeSession(
                      project: work.project,
                      path: work.current?.path,
                      visible: entry.key == _selected,
                    ),
                  ),
                ),
              ),
            ),
      ],
    );
  }

  Widget _pane(
    IdePanel panel,
    bool visible,
    double left,
    double width,
    Widget child,
  ) {
    return Positioned(
      key: ValueKey(panel),
      left: left,
      top: 0,
      bottom: 0,
      width: width,
      child: Offstage(
        offstage: !visible,
        child: ExcludeFocus(
          excluding: !visible,
          child: TickerMode(
            enabled: visible,
            child: ExcludeSemantics(
              excluding: !visible,
              child: panel.isTool && panel != IdePanel.draft
                  ? TooltipTheme(data: TooltipTheme.of(context), child: child)
                  : child,
            ),
          ),
        ),
      ),
    );
  }
}
