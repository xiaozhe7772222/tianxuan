part of 'ide_shell.dart';

typedef _OpenFile = void Function(String path, {bool keyboard});

/// Only explicit activation keys hand focus to the editor. In particular,
/// a tap while a hardware key is held must still behave as a pointer tap.
Widget _fileKeys(Key key, VoidCallback activate, Widget child) {
  return CallbackShortcuts(
    key: key,
    bindings: {
      const SingleActivator(LogicalKeyboardKey.enter): activate,
      const SingleActivator(LogicalKeyboardKey.numpadEnter): activate,
      const SingleActivator(LogicalKeyboardKey.space): activate,
    },
    child: child,
  );
}

/// A folder name or even the snapshot object may be reused after a refresh.
/// Permanently retire its old actions when the listing starts to change.
class _DirectoryActivation {
  _DirectoryActivation(this.work)
    : directory = work.directory,
      snapshot = work.snapshot,
      _loading = work.loading,
      _fault = work.listFault;
  final WorkspaceController work;
  final String directory;
  final DirectorySnapshot? snapshot;
  final bool _loading;
  final WorkspaceFault? _fault;
  bool _retired = false;
  bool get current =>
      !_retired &&
      work.directory == directory &&
      identical(work.snapshot, snapshot) &&
      // Failed and pending listings both have no snapshot. A new attempt
      // must still retire an old retry, even if it fails identically.
      work.loading == _loading &&
      work.listFault == _fault;
  void retire() => _retired = true;
  VoidCallback guard(Future<void> Function() request) => () {
    if (current) unawaited(request());
  };
}

class _Files extends StatelessWidget {
  const _Files({
    required this.listing,
    required this.onOpen,
    required this.headerHeight,
  });
  final double headerHeight;
  final _DirectoryActivation listing;
  final _OpenFile onOpen;

  @override
  Widget build(BuildContext context) {
    final work = listing.work;
    final items = listing.snapshot?.entries ?? const <WorkspaceEntry>[];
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
                    key: ValueKey((listing, 'up')),
                    tooltip: '上一级',
                    icon: const Icon(Icons.arrow_upward_rounded),
                    onPressed: listing.guard(work.up),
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
                  key: ValueKey((listing, 'refresh')),
                  tooltip: '刷新目录',
                  icon: const Icon(Icons.refresh_rounded),
                  onPressed: work.loading ? null : listing.guard(work.refresh),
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
                                key: ObjectKey(listing),
                                text: work.listFault!.message,
                                retry: listing.guard(work.refresh),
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
                      if (!listing.current) return const SizedBox.shrink();
                      final entry = items[index - 1];
                      final path = work.childPath(entry);
                      final selected = path == work.current?.path;
                      final key = ValueKey((listing, path));
                      void open({bool keyboard = false}) {
                        if (!listing.current) return;
                        if (entry.isDirectory) {
                          unawaited(work.browse(path));
                        } else {
                          onOpen(path, keyboard: keyboard);
                        }
                      }

                      final row = Tooltip(
                        key: entry.isDirectory ? key : null,
                        message: path,
                        child: Material(
                          color: selected ? _active : Colors.transparent,
                          borderRadius: BorderRadius.circular(8),
                          child: InkWell(
                            key: ValueKey('ide.file.' + path),
                            borderRadius: BorderRadius.circular(8),
                            onTap: open,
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
                          : _fileKeys(key, () => open(keyboard: true), row);
                    },
                  ),
          ),
        ],
      ),
    );
  }
}

class _Notice extends StatelessWidget {
  const _Notice({super.key, required this.text, this.retry});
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
    required this.listing,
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
  final _DirectoryActivation listing;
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
      final first = listing.snapshot?.entries
          .where((e) => !e.isDirectory)
          .firstOrNull;
      // Freeze the path together with its label, never combine the old name
      // with a different directory at the time of a tap.
      final path = first != null && listing.current
          ? work.childPath(first)
          : null;
      void open({bool keyboard = false}) {
        if (path == null || !activation.current || !listing.current) return;
        onOpen(path, keyboard: keyboard);
      }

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
              if (treeVisible && first != null && path != null)
                _fileKeys(
                  ValueKey((listing, activation)),
                  () => open(keyboard: true),
                  TextButton.icon(
                    key: const ValueKey('ide.openFirst'),
                    onPressed: open,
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
        final finding = search.owns(active);
        final lineHeight =
            short && active.ready && !finding && active.fault == null
            ? _editorLineHeight(context, active)
            : 0.0;
        // A 48dp header and divider can take more than half the space left
        // above the keyboard. Keep the same editable in the same Flex slot;
        // only move its controls when a whole line no longer fits.
        final aside =
            lineHeight > 0 &&
            constraints.maxHeight - headerHeight - 1 < lineHeight;
        final inlineRestore = !aside && constraints.maxWidth >= 480;
        final tabs = LayoutBuilder(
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
        );
        final findButton = IconButton(
          key: const ValueKey('ide.inFile'),
          tooltip: '文件内查找（Ctrl+F / ⌘F）',
          onPressed: active.ready ? activation.guard(findInFile) : null,
          icon: const Icon(Icons.find_in_page_outlined),
        );
        final displayButton = _DisplayMenu(
          activation: activation,
          goToLine: jump,
          restore: inlineRestore ? null : onRestore,
        );
        final saveButton = active.saving
            ? const SizedBox(
                width: 48,
                child: Center(
                  child: SizedBox.square(
                    dimension: 16,
                    child: CircularProgressIndicator(strokeWidth: 2),
                  ),
                ),
              )
            : IconButton(
                key: const ValueKey('ide.save'),
                tooltip: '保存（Ctrl+S / ⌘S）',
                onPressed: active.dirty ? save : null,
                icon: const Icon(Icons.save_outlined),
              );
        final closeButton = IconButton(
          key: const ValueKey('ide.close'),
          tooltip: '关闭当前文件',
          onPressed: active.saving
              ? null
              : activation.guard(() => onClose(active)),
          icon: const Icon(Icons.close_rounded),
        );

        return Flex(
          direction: aside ? Axis.horizontal : Axis.vertical,
          textDirection: aside ? TextDirection.rtl : null,
          children: [
            if (aside)
              SizedBox(
                width: constraints.maxWidth >= 384 ? 192 : 96,
                child: SingleChildScrollView(
                  key: const ValueKey('ide.shortEditorTools'),
                  primary: false,
                  child: Column(
                    children: [
                      SizedBox(height: 48, child: tabs),
                      Wrap(
                        key: ObjectKey(activation),
                        children: [
                          for (final action in [
                            saveButton,
                            displayButton,
                            findButton,
                            closeButton,
                          ])
                            SizedBox.square(dimension: 48, child: action),
                        ],
                      ),
                    ],
                  ),
                ),
              )
            else
              SizedBox(
                height: headerHeight,
                child: finding
                    ? _FindBar(
                        search: search,
                        close: closeFind,
                        detailed: constraints.maxWidth >= 520,
                      )
                    : Row(
                        children: [
                          Expanded(child: tabs),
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
                                  icon: const Icon(
                                    Icons.copy_outlined,
                                    size: 18,
                                  ),
                                ),
                              findButton,
                              displayButton,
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
                              saveButton,
                              closeButton,
                            ],
                          ),
                        ],
                      ),
              ),
            if (aside)
              const VerticalDivider(width: 1, thickness: 1, color: _border)
            else if (headerHeight >= 1)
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
              key: const ValueKey('ide.editor.body'),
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
                        lineHeight: lineHeight,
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
