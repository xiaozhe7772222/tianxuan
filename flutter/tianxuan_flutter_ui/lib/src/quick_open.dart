part of 'ide_shell.dart';

/// One row in the current-directory / open-tab picker. These values are always
/// derived from validated listings or live buffers, never directly from input.
class _QuickEntry {
  const _QuickEntry(this.path, {this.folder = false, this.tab});
  final String path;
  final bool folder;
  final EditorBuffer? tab;

  // A tab and the file beneath it have the same path but different actions.
  static bool sameTarget(_QuickEntry? a, _QuickEntry? b) =>
      a?.path == b?.path && a?.folder == b?.folder && identical(a?.tab, b?.tab);

  String get name => path.split('/').last;
  String get detail {
    if (folder) return '文件夹';
    if (tab == null) return '文件';
    final status = tab!.dirty ? '未保存' : '已打开';
    return path == name ? status : status + ' · ' + path;
  }
}

typedef _Pick = ({_QuickEntry entry, bool keyboard});
typedef _QuickInput = ({int selection, int results, _QuickEntry? entry});

/// Filtering never scans the filesystem. A folder is read only after an explicit
/// choice. Preview requests use a disposable, independent directory owner so
/// closing the dialog cannot replace the visible tree, its loading flag or tabs.
class _QuickOpen extends StatefulWidget {
  const _QuickOpen(this.work);
  final WorkspaceController work;

  @override
  State<_QuickOpen> createState() => _QuickOpenState();
}

class _QuickOpenState extends State<_QuickOpen> {
  final _query = TextEditingController();
  final _input = FocusNode(debugLabel: 'file finder');
  final _scroll = ScrollController();
  WorkspaceController? _preview;
  WorkspaceController get _folder => _preview ?? widget.work;
  int _index = 0;
  int _selectionRevision = 0;
  int _resultsRevision = 0;
  double _rowHeight = 56;
  bool _done = false;
  List<_QuickEntry> _hits = const [];
  _QuickEntry? get _selected => _index < _hits.length ? _hits[_index] : null;

  @override
  void initState() {
    super.initState();
    widget.work.addListener(_rebuildHits);
    _rebuildHits(initial: true);
  }

  @override
  void dispose() {
    widget.work.removeListener(_rebuildHits);
    _preview?.removeListener(_rebuildHits);
    _preview?.dispose();
    _scroll.dispose();
    _query.dispose();
    _input.dispose();
    super.dispose();
  }

  void _rebuildHits({bool initial = false, bool reset = false}) {
    if (!mounted || _done) return;
    final previous = reset ? null : _selected;
    final search = _query.text.toLowerCase();
    final groups = List.generate(4, (_) => <_QuickEntry>[]);
    void add(_QuickEntry entry) {
      if (search.isEmpty) {
        groups.first.add(entry);
        return;
      }
      final name = entry.name.toLowerCase();
      if (name == search) {
        groups[0].add(entry);
      } else if (name.startsWith(search)) {
        groups[1].add(entry);
      } else if (name.contains(search)) {
        groups[2].add(entry);
      } else if (entry.path.toLowerCase().contains(search)) {
        groups[3].add(entry);
      }
    }

    final seen = <String>{};
    for (final tab in widget.work.tabs.where((t) => t.ready)) {
      seen.add(tab.path);
      add(_QuickEntry(tab.path, tab: tab));
    }
    for (final item in _folder.snapshot?.entries ?? const <WorkspaceEntry>[]) {
      final path = _folder.childPath(item);
      if (item.isDirectory || seen.add(path)) {
        add(_QuickEntry(path, folder: item.isDirectory));
      }
    }
    final results = groups.expand((group) => group).toList(growable: false);
    // A held pointer belongs to one continuous row, not just its displayed
    // name. Keep unchanged slots alive across unrelated host notifications.
    var changed = results.length != _hits.length;
    for (var i = 0; i < results.length && i < _hits.length; i++) {
      if (_QuickEntry.sameTarget(_hits[i], results[i])) {
        results[i] = _hits[i];
      } else {
        changed = true;
      }
    }
    _hits = results;
    final retained = previous == null
        ? -1
        : _hits.indexWhere(
            (item) =>
                item.path == previous.path && item.folder == previous.folder,
          );
    _index = retained < 0 ? 0 : retained;
    if (!initial) {
      // Host/preview updates are synchronous, the next frame is not. Retire
      // the old input handlers even if the old path returns before that frame.
      // Explicit typing and arrow moves can still be submitted immediately.
      if (!reset) {
        if (changed) _resultsRevision++;
        if (!_QuickEntry.sameTarget(previous, _selected)) _selectionRevision++;
      }
      setState(() {});
      _reveal();
    }
  }

  void _reveal() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_scroll.hasClients || _done) return;
      final position = _scroll.position;
      final top = _index * _rowHeight;
      final bottom = top + _rowHeight;
      if (top < position.pixels) {
        _scroll.jumpTo(top.clamp(0, position.maxScrollExtent).toDouble());
      } else if (bottom > position.pixels + position.viewportDimension) {
        _scroll.jumpTo(
          (bottom - position.viewportDimension)
              .clamp(0, position.maxScrollExtent)
              .toDouble(),
        );
      }
    });
  }

  void _browse(String path) {
    if (_done) return;
    _query.clear();
    _hits = const [];
    _index = 0;
    if (_preview == null) {
      _preview = WorkspaceController(
        project: widget.work.project,
        files: widget.work.files,
      )..addListener(_rebuildHits);
    }
    unawaited(_folder.browse(path));
    _input.requestFocus();
  }

  void _up() {
    final path = _folder.directory;
    if (path.isEmpty) return;
    final slash = path.lastIndexOf('/');
    _browse(slash < 0 ? '' : path.substring(0, slash));
  }

  void _submit(_QuickInput input, {bool keyboard = false}) {
    if (!mounted || input.selection != _selectionRevision || _composing) return;
    // A stable active tab may survive a reorder. It can still be selected,
    // but an immediate arrow or filter must not submit an unseen neighbor.
    if (input.results != _resultsRevision &&
        !_QuickEntry.sameTarget(input.entry, _selected)) {
      return;
    }
    _activate(_index, keyboard: keyboard);
  }

  void _activate(int index, {bool keyboard = false}) {
    if (!mounted || _done || index < 0 || index >= _hits.length) return;
    final entry = _hits[index];
    if (entry.folder) {
      _browse(entry.path);
      return;
    }
    _done = true;
    Navigator.of(context).pop<_Pick>((entry: entry, keyboard: keyboard));
  }

  void _dismiss() {
    if (_done) return;
    _done = true;
    Navigator.of(context).pop();
  }

  bool get _composing =>
      _query.value.composing.isValid && !_query.value.composing.isCollapsed;

  KeyEventResult _key(KeyEvent event, _QuickInput input) {
    if (!mounted || event is KeyUpEvent || !_input.hasFocus) {
      return KeyEventResult.ignored;
    }
    final key = event.logicalKey;
    // Let an IME accept or dismiss its candidate before the picker can act.
    if (_composing) return KeyEventResult.skipRemainingHandlers;
    final physical = HardwareKeyboard.instance;
    if (key == LogicalKeyboardKey.escape) {
      if (event is KeyDownEvent) _dismiss();
      return KeyEventResult.handled;
    }
    if ((key == LogicalKeyboardKey.arrowUp && physical.isAltPressed) ||
        (key == LogicalKeyboardKey.backspace && _query.text.isEmpty)) {
      if (event is KeyDownEvent) _up();
      return KeyEventResult.handled;
    }
    if (physical.isControlPressed ||
        physical.isMetaPressed ||
        physical.isAltPressed ||
        physical.isShiftPressed) {
      return KeyEventResult.ignored;
    }
    if (key == LogicalKeyboardKey.arrowDown ||
        key == LogicalKeyboardKey.arrowUp) {
      if (_hits.isNotEmpty) {
        final delta = key == LogicalKeyboardKey.arrowDown ? 1 : -1;
        setState(() => _index = (_index + delta) % _hits.length);
        _reveal();
      }
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.enter ||
        key == LogicalKeyboardKey.numpadEnter) {
      if (event is KeyDownEvent) _submit(input, keyboard: true);
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    final directory = _folder.directory;
    final title = directory.isEmpty ? widget.work.project : directory;
    final results = _hits;
    final count = results.length;
    final loading = _folder.loading;
    final fault = _folder.listFault;
    final limited = _folder.snapshot?.limited == true;
    final selected = _selected;
    final input = (
      selection: _selectionRevision,
      results: _resultsRevision,
      entry: selected,
    );
    _rowHeight = 22 + MediaQuery.textScalerOf(context).scale(34);
    return Dialog(
      key: const ValueKey('ide.finder'),
      backgroundColor: Colors.white,
      insetPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 580, maxHeight: 510),
        child: LayoutBuilder(
          builder: (context, size) {
            final short = size.maxHeight < 240;
            final hint = loading
                ? '读取目录中…'
                : fault?.message ?? (limited ? '目录结果受限' : '当前目录和已打开的文件');
            return Column(
              children: [
                if (!short)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(16, 14, 16, 2),
                    child: Row(
                      children: [
                        const Text(
                          '快速打开',
                          style: TextStyle(
                            color: _ink,
                            fontWeight: FontWeight.w600,
                            fontSize: 15,
                          ),
                        ),
                        const SizedBox(width: 12),
                        Expanded(
                          child: Text(
                            title,
                            textAlign: TextAlign.right,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(color: _muted, fontSize: 13),
                          ),
                        ),
                      ],
                    ),
                  ),
                Row(
                  children: [
                    if (directory.isNotEmpty)
                      IconButton(
                        key: const ValueKey('ide.finder.up'),
                        tooltip: '上一级',
                        onPressed: _up,
                        icon: const Icon(Icons.arrow_upward_rounded),
                      )
                    else
                      const SizedBox(
                        width: 46,
                        child: Icon(Icons.search_rounded),
                      ),
                    Expanded(
                      child: Focus(
                        canRequestFocus: false,
                        onKeyEvent: (_, event) => _key(event, input),
                        child: TextField(
                          key: const ValueKey('ide.finder.input'),
                          controller: _query,
                          focusNode: _input,
                          autofocus: true,
                          textInputAction: TextInputAction.go,
                          onEditingComplete: () {},
                          onSubmitted: (_) => _submit(input),
                          onChanged: (_) => _rebuildHits(reset: true),
                          enableSuggestions: false,
                          autocorrect: false,
                          smartDashesType: SmartDashesType.disabled,
                          smartQuotesType: SmartQuotesType.disabled,
                          decoration: const InputDecoration(
                            border: InputBorder.none,
                            hintText: '筛选文件或文件夹',
                          ),
                        ),
                      ),
                    ),
                    if (fault != null)
                      IconButton(
                        key: const ValueKey('ide.finder.retry'),
                        tooltip: '重试',
                        onPressed: () => _browse(directory),
                        icon: const Icon(Icons.refresh_rounded),
                      ),
                    IconButton(
                      key: const ValueKey('ide.finder.close'),
                      tooltip: '关闭快速打开',
                      onPressed: _dismiss,
                      icon: const Icon(Icons.close_rounded),
                    ),
                  ],
                ),
                const Divider(height: 1, color: _border),
                if (!short)
                  Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 14,
                      vertical: 6,
                    ),
                    child: Row(
                      children: [
                        Expanded(
                          child: Text(
                            hint,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              color: fault == null
                                  ? _muted
                                  : const Color(0xff85400c),
                              fontSize: 12,
                            ),
                          ),
                        ),
                        const SizedBox(width: 8),
                        Text(
                          count.toString() + ' 项',
                          style: const TextStyle(fontSize: 12, color: _muted),
                        ),
                      ],
                    ),
                  ),
                Expanded(
                  child: Semantics(
                    liveRegion: true,
                    label:
                        hint +
                        '，' +
                        count.toString() +
                        ' 项' +
                        (selected == null ? '' : '，已选 ' + selected.path),
                    child: count == 0
                        ? Center(
                            child: SingleChildScrollView(
                              child: Text(
                                loading || fault != null || limited
                                    ? hint
                                    : _query.text.isEmpty
                                    ? '空目录'
                                    : '没有匹配的文件或文件夹',
                                textAlign: TextAlign.center,
                                style: const TextStyle(color: _muted),
                              ),
                            ),
                          )
                        : ListView.builder(
                            key: const ValueKey('ide.finder.results'),
                            controller: _scroll,
                            itemExtent: _rowHeight,
                            itemCount: count,
                            itemBuilder: (context, i) {
                              final entry = results[i];
                              final active = identical(entry, selected);
                              void choose() {
                                if (i < _hits.length &&
                                    identical(_hits[i], entry))
                                  _activate(i);
                              }

                              return Semantics(
                                key: ObjectKey(entry),
                                selected: active,
                                button: true,
                                onTap: choose,
                                excludeSemantics: true,
                                label: entry.name + '，' + entry.detail,
                                child: Material(
                                  color: active ? _active : Colors.white,
                                  child: InkWell(
                                    key: ValueKey(
                                      (entry.folder
                                              ? 'ide.finder.folder.'
                                              : 'ide.finder.item.') +
                                          entry.path,
                                    ),
                                    onTap: choose,
                                    child: Row(
                                      children: [
                                        const SizedBox(width: 14),
                                        Icon(
                                          entry.folder
                                              ? Icons.folder_outlined
                                              : Icons.description_outlined,
                                          color: active ? _accent : _muted,
                                          size: 20,
                                        ),
                                        const SizedBox(width: 10),
                                        Expanded(
                                          child: Column(
                                            crossAxisAlignment:
                                                CrossAxisAlignment.start,
                                            mainAxisAlignment:
                                                MainAxisAlignment.center,
                                            children: [
                                              Text(
                                                entry.name,
                                                maxLines: 1,
                                                overflow: TextOverflow.ellipsis,
                                                style: const TextStyle(
                                                  color: _ink,
                                                  fontSize: 14,
                                                  height: 1.25,
                                                ),
                                              ),
                                              const SizedBox(height: 2),
                                              Text(
                                                entry.detail,
                                                maxLines: 1,
                                                overflow: TextOverflow.ellipsis,
                                                style: const TextStyle(
                                                  color: _muted,
                                                  fontSize: 12,
                                                  height: 1.25,
                                                ),
                                              ),
                                            ],
                                          ),
                                        ),
                                        if (active)
                                          Icon(
                                            entry.folder
                                                ? Icons.chevron_right_rounded
                                                : Icons.keyboard_return_rounded,
                                            size: 18,
                                            color: _accent,
                                          ),
                                        const SizedBox(width: 14),
                                      ],
                                    ),
                                  ),
                                ),
                              );
                            },
                          ),
                  ),
                ),
                if (!short && size.maxWidth >= 480)
                  const Padding(
                    padding: EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                    child: Text(
                      '↑ ↓ 选择   ·   Enter 打开   ·   Alt+↑ 上级   ·   Esc 取消',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(color: _muted, fontSize: 12),
                    ),
                  ),
              ],
            );
          },
        ),
      ),
    );
  }
}
