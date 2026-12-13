part of 'ide_shell.dart';

typedef _OpenFile = void Function(String path, {bool keyboard});

/// Only explicit activation keys hand focus to the editor. In particular,
/// a tap while a hardware key is held must still behave as a pointer tap.
Widget _fileKeys(String path, _OpenFile open, Widget child) {
  void activate() => open(path, keyboard: true);
  return CallbackShortcuts(
    bindings: {
      const SingleActivator(LogicalKeyboardKey.enter): activate,
      const SingleActivator(LogicalKeyboardKey.numpadEnter): activate,
      const SingleActivator(LogicalKeyboardKey.space): activate,
    },
    child: child,
  );
}

class _Files extends StatelessWidget {
  const _Files({
    required this.work,
    required this.onOpen,
    required this.headerHeight,
  });
  final double headerHeight;
  final WorkspaceController work;
  final _OpenFile onOpen;

  @override
  Widget build(BuildContext context) {
    final items = work.snapshot?.entries ?? const <WorkspaceEntry>[];
    return DecoratedBox(
      key: const ValueKey('ide.files'),
      decoration: const BoxDecoration(
        color: _side,
        border: Border(right: BorderSide(color: _border)),
      ),
      child: Column(
        children: [
          SizedBox(
            height: headerHeight,
            child: Row(
              children: [
                if (work.directory.isNotEmpty)
                  IconButton(
                    tooltip: '上一级',
                    icon: const Icon(Icons.arrow_upward_rounded),
                    onPressed: work.up,
                  )
                else
                  const SizedBox(width: 16),
                Expanded(
                  child: Tooltip(
                    message: work.directory.isEmpty
                        ? work.project
                        : work.directory,
                    child: Text(
                      work.directory.isEmpty ? '项目文件' : work.directory,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        fontSize: 13,
                        color: _muted,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                ),
                IconButton(
                  tooltip: '刷新目录',
                  icon: const Icon(Icons.refresh_rounded),
                  onPressed: work.loading ? null : work.refresh,
                ),
              ],
            ),
          ),
          Expanded(
            child: work.loading
                ? const Align(
                    alignment: Alignment.topCenter,
                    child: LinearProgressIndicator(minHeight: 2),
                  )
                : ListView.builder(
                    key: PageStorageKey(
                      'directory:' + work.project + '/' + work.directory,
                    ),
                    padding: const EdgeInsets.symmetric(horizontal: 8),
                    itemCount: items.length + 1,
                    itemBuilder: (context, index) {
                      if (index == 0) {
                        return Column(
                          children: [
                            if (work.snapshot?.limited == true)
                              const _Notice(text: '目录列表受限，部分条目可能未显示。'),
                            if (work.listFault != null)
                              _Notice(
                                text: work.listFault!.message,
                                retry: work.refresh,
                              )
                            else if (items.isEmpty && work.snapshot != null)
                              const Padding(
                                padding: EdgeInsets.all(16),
                                child: Text(
                                  '空目录',
                                  style: TextStyle(color: _muted),
                                ),
                              ),
                          ],
                        );
                      }
                      final entry = items[index - 1];
                      final path = work.childPath(entry);
                      final selected = path == work.current?.path;
                      final row = Tooltip(
                        message: path,
                        child: Material(
                          color: selected ? _active : Colors.transparent,
                          borderRadius: BorderRadius.circular(8),
                          child: InkWell(
                            key: ValueKey('ide.file.' + path),
                            borderRadius: BorderRadius.circular(8),
                            onTap: () {
                              if (entry.isDirectory) {
                                unawaited(work.browse(path));
                              } else {
                                onOpen(path);
                              }
                            },
                            child: SizedBox(
                              height: 46,
                              child: Row(
                                children: [
                                  const SizedBox(width: 10),
                                  Icon(
                                    entry.isDirectory
                                        ? Icons.folder_outlined
                                        : Icons.description_outlined,
                                    size: 18,
                                    color: entry.isDirectory || selected
                                        ? _accent
                                        : _muted,
                                  ),
                                  const SizedBox(width: 9),
                                  Expanded(
                                    child: Text(
                                      entry.name,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: TextStyle(
                                        color: selected ? _accent : _ink,
                                        fontSize: 14,
                                      ),
                                    ),
                                  ),
                                  if (entry.isDirectory)
                                    const Icon(
                                      Icons.chevron_right_rounded,
                                      size: 17,
                                    ),
                                  const SizedBox(width: 8),
                                ],
                              ),
                            ),
                          ),
                        ),
                      );
                      return entry.isDirectory
                          ? row
                          : _fileKeys(path, onOpen, row);
                    },
                  ),
          ),
        ],
      ),
    );
  }
}

class _Notice extends StatelessWidget {
  const _Notice({required this.text, this.retry});
  final String text;
  final VoidCallback? retry;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      liveRegion: true,
      child: Container(
        color: const Color(0xfffff3e8),
        width: double.infinity,
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
        child: Wrap(
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            Text(
              text,
              style: const TextStyle(color: Color(0xff85400c), fontSize: 13),
            ),
            if (retry != null)
              TextButton(onPressed: retry, child: const Text('重试')),
          ],
        ),
      ),
    );
  }
}

/// One uninterrupted tab selection, independent of text and save revisions.
/// A -> B -> A must retire A's old controls even without an intervening frame.
class _EditorActivation {
  _EditorActivation(this.work) : buffer = work.current;
  final WorkspaceController work;
  final EditorBuffer? buffer;
  bool _retired = false;
  bool get current => !_retired && identical(work.current, buffer);
  void retire() => _retired = true;
  VoidCallback guard(VoidCallback action) => () {
    if (current) action();
  };
}

class _Editor extends StatelessWidget {
  const _Editor({
    required this.activation,
    required this.onClose,
    required this.onRestore,
    required this.editorFocus,
    required this.search,
    required this.lines,
    required this.goToLine,
    required this.findInFile,
    required this.closeFind,
    required this.headerHeight,
    required this.onFiles,
    required this.treeVisible,
    required this.onOpen,
  });
  final _EditorActivation activation;
  final ValueChanged<EditorBuffer> onClose;
  final ValueChanged<EditorBuffer> onRestore;
  final FocusNode editorFocus;
  final _InFileSearch search;
  final _LineGuide lines;
  final VoidCallback goToLine;
  final VoidCallback findInFile;
  final VoidCallback closeFind;
  final double headerHeight;
  final VoidCallback onFiles;
  final bool treeVisible;
  final _OpenFile onOpen;

  @override
  Widget build(BuildContext context) {
    final work = activation.work;
    final active = activation.buffer;
    if (active == null) {
      final first = work.snapshot?.entries
          .where((e) => !e.isDirectory)
          .firstOrNull;
      return Center(
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(Icons.code_rounded, size: 36, color: _muted),
              const SizedBox(height: 12),
              const Text(
                '选择一个文件开始编辑',
                style: TextStyle(
                  fontSize: 16,
                  fontWeight: FontWeight.w500,
                  color: _ink,
                ),
              ),
              const SizedBox(height: 8),
              if (treeVisible && first != null)
                _fileKeys(
                  work.childPath(first),
                  onOpen,
                  TextButton.icon(
                    key: const ValueKey('ide.openFirst'),
                    onPressed: () => onOpen(work.childPath(first)),
                    icon: const Icon(Icons.description_outlined),
                    label: Text(
                      '打开 ' + first.name,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                )
              else if (treeVisible)
                const Text('从左侧浏览项目目录', style: TextStyle(color: _muted))
              else
                TextButton.icon(
                  onPressed: onFiles,
                  icon: const Icon(Icons.folder_open_rounded),
                  label: const Text('浏览项目文件'),
                ),
            ],
          ),
        ),
      );
    }
    final save = activation.guard(() {
      if (active.dirty && !active.saving) unawaited(work.save(active));
    });
    final jump = activation.guard(goToLine);

    return LayoutBuilder(
      builder: (context, constraints) {
        final short = constraints.maxHeight < 240;
        final inlineRestore = constraints.maxWidth >= 480;
        return Column(
          children: [
            SizedBox(
              height: headerHeight,
              child: search.owns(active)
                  ? _FindBar(
                      search: search,
                      close: closeFind,
                      detailed: constraints.maxWidth >= 520,
                    )
                  : Row(
                      children: [
                        Expanded(
                          child: LayoutBuilder(
                            builder: (context, strip) => SingleChildScrollView(
                              scrollDirection: Axis.horizontal,
                              child: Row(
                                children: [
                                  for (final tab in work.tabs)
                                    _FileTab(
                                      key: ObjectKey(tab),
                                      buffer: tab,
                                      stripWidth: strip.maxWidth,
                                      selected: tab == active,
                                      select: () => work.select(tab),
                                    ),
                                ],
                              ),
                            ),
                          ),
                        ),
                        // Cancel an in-flight tap across selection changes.
                        // Keep the tab strip and editor outside this key.
                        Row(
                          key: ObjectKey(activation),
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            if (!short && constraints.maxWidth >= 440)
                              IconButton(
                                tooltip: '复制全文',
                                onPressed: active.ready
                                    ? activation.guard(
                                        () => unawaited(
                                          Clipboard.setData(
                                            ClipboardData(
                                              text: active.text.text,
                                            ),
                                          ),
                                        ),
                                      )
                                    : null,
                                icon: const Icon(Icons.copy_outlined, size: 18),
                              ),
                            IconButton(
                              key: const ValueKey('ide.inFile'),
                              tooltip: '文件内查找（Ctrl+F / ⌘F）',
                              onPressed: active.ready
                                  ? activation.guard(findInFile)
                                  : null,
                              icon: const Icon(Icons.find_in_page_outlined),
                            ),
                            _DisplayMenu(
                              activation: activation,
                              goToLine: jump,
                              restore: inlineRestore ? null : onRestore,
                            ),
                            if (inlineRestore && active.dirty)
                              ValueListenableBuilder(
                                valueListenable: active.text,
                                builder: (_, _, _) => IconButton(
                                  key: const ValueKey('ide.restore'),
                                  tooltip: '放弃修改，保留当前标签页',
                                  icon: const Icon(Icons.restore_rounded),
                                  color: const Color(0xffac2828),
                                  onPressed: _canRestore(active)
                                      ? activation.guard(
                                          () => onRestore(active),
                                        )
                                      : null,
                                ),
                              ),
                            if (active.saving)
                              const SizedBox(
                                width: 48,
                                child: Center(
                                  child: SizedBox.square(
                                    dimension: 16,
                                    child: CircularProgressIndicator(
                                      strokeWidth: 2,
                                    ),
                                  ),
                                ),
                              )
                            else
                              IconButton(
                                key: const ValueKey('ide.save'),
                                tooltip: '保存（Ctrl+S / ⌘S）',
                                onPressed: active.dirty ? save : null,
                                icon: const Icon(Icons.save_outlined),
                              ),
                            IconButton(
                              key: const ValueKey('ide.close'),
                              tooltip: '关闭当前文件',
                              onPressed: active.saving
                                  ? null
                                  : activation.guard(() => onClose(active)),
                              icon: const Icon(Icons.close_rounded),
                            ),
                          ],
                        ),
                      ],
                    ),
            ),
            if (headerHeight >= 1)
              const Divider(height: 1, thickness: 1, color: _border),
            if (active.fault != null)
              Flexible(
                key: ObjectKey(activation),
                flex: short ? 2 : 1,
                fit: FlexFit.loose,
                child: SingleChildScrollView(
                  child: _Notice(
                    text: active.fault!.message,
                    retry: active.ready
                        ? null
                        : activation.guard(
                            () => unawaited(work.open(active.path)),
                          ),
                  ),
                ),
              ),
            Expanded(
              flex: short ? 3 : 4,
              child: active.ready
                  ? CallbackShortcuts(
                      bindings: {
                        const SingleActivator(
                          LogicalKeyboardKey.keyS,
                          control: true,
                        ): save,
                        const SingleActivator(
                          LogicalKeyboardKey.keyS,
                          meta: true,
                        ): save,
                      },
                      child: _EditorViewport(
                        key: ObjectKey(active),
                        focusNode: editorFocus,
                        search: search,
                        lines: lines,
                        goToLine: jump,
                        work: work,
                        buffer: active,
                      ),
                    )
                  : active.fault != null
                  ? const SizedBox.shrink()
                  : const Center(child: CircularProgressIndicator()),
            ),
            if (!short && active.ready)
              Container(
                height: 34,
                padding: const EdgeInsets.symmetric(horizontal: 14),
                decoration: const BoxDecoration(
                  border: Border(top: BorderSide(color: _border)),
                ),
                child: DefaultTextStyle(
                  style: Theme.of(context).textTheme.bodySmall!
                      .copyWith(color: _muted),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  child: Row(
                    children: [
                      Expanded(child: Text(active.path)),
                      if (constraints.maxWidth >= 520) ...[
                        const SizedBox(width: 8),
                        Flexible(
                          child: ListenableBuilder(
                            listenable: lines,
                            builder: (_, _) => Text(lines.index.stats),
                          ),
                        ),
                      ],
                      const SizedBox(width: 8),
                      Text(active.font.toStringAsFixed(0) + ' sp'),
                      const SizedBox(width: 10),
                      Flexible(
                        child: Text(
                          active.saving
                              ? '正在保存'
                              : active.dirty
                              ? '未保存'
                              : 'UTF-8',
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
}

class _FileTab extends StatefulWidget {
  const _FileTab({
    super.key,
    required this.buffer,
    required this.stripWidth,
    required this.selected,
    required this.select,
  });
  final EditorBuffer buffer;
  final double stripWidth;
  final bool selected;
  final VoidCallback select;

  @override
  State<_FileTab> createState() => _FileTabState();
}

class _FileTabState extends State<_FileTab> {
  @override
  void initState() {
    super.initState();
    _reveal();
  }

  @override
  void didUpdateWidget(_FileTab oldWidget) {
    super.didUpdateWidget(oldWidget);
    // Real strip width includes the space consumed by the editor actions.
    // Do not jump back on unrelated rebuilds while browsing other tabs.
    if (widget.selected != oldWidget.selected ||
        widget.stripWidth != oldWidget.stripWidth)
      _reveal();
  }

  void _reveal() {
    if (!widget.selected) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && widget.selected) {
        Scrollable.ensureVisible(context, alignment: .5);
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final buffer = widget.buffer;
    return Tooltip(
      message: buffer.path,
      child: InkWell(
        key: ValueKey('ide.tab.' + buffer.path),
        onTap: widget.select,
        child: Container(
          constraints: const BoxConstraints(maxWidth: 156),
          height: 48,
          padding: const EdgeInsets.symmetric(horizontal: 12),
          decoration: BoxDecoration(
            border: Border(
              bottom: BorderSide(
                color: widget.selected ? _accent : Colors.transparent,
                width: 2,
              ),
            ),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (buffer.dirty)
                const Padding(
                  padding: EdgeInsets.only(right: 5),
                  child: Icon(
                    Icons.circle,
                    size: 7,
                    color: _accent,
                    semanticLabel: '未保存',
                  ),
                ),
              Flexible(
                child: Text(
                  buffer.name,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 13,
                    color: widget.selected ? _ink : _muted,
                    fontWeight: widget.selected
                        ? FontWeight.w600
                        : FontWeight.normal,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
