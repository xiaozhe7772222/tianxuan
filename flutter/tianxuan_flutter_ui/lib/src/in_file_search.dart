part of 'ide_shell.dart';

/// Local to one mounted workbench. Searching never calls a workspace port or
/// changes the editor's selection while the query owns focus.
class _InFileSearch extends ChangeNotifier {
  _InFileSearch() {
    query.addListener(_rescan);
  }
  final query = TextEditingController();
  final input = FocusNode(debugLabel: 'find in current draft');
  EditorBuffer? _owner;
  FileMatches? _matches;
  FileHit? _hit;
  int _index = 0;
  Timer? _pending;
  bool restoreFocus = false;

  bool get active => _owner != null;
  bool owns(EditorBuffer? buffer) => active && identical(buffer, _owner);
  bool get composing =>
      query.value.composing.isValid && !query.value.composing.isCollapsed;
  bool get busy => _matches?.complete == false;
  bool get navigable => _hit != null;
  String get count => busy
      ? '…'
      : _hit == null
      ? '0/0'
      : (_index + 1).toString() + '/' + _matches!.count.toString();
  String get position {
    final hit = _hit;
    if (hit == null)
      return busy || query.text.isEmpty || composing ? '' : '未找到';
    return '行 ' + hit.line.toString() + ' · 列 ' + hit.column.toString();
  }

  String get status {
    final hit = _hit;
    if (composing) return '正在输入';
    if (busy) return '正在查找';
    if (hit == null) return query.text.isEmpty ? '输入要查找的文字，区分大小写' : '未找到匹配项';
    return '第 ' +
        (_index + 1).toString() +
        ' 处，共 ' +
        _matches!.count.toString() +
        ' 处，第 ' +
        hit.line.toString() +
        ' 行，第 ' +
        hit.column.toString() +
        ' 列';
  }

  TextSelection? range(EditorBuffer? buffer) {
    final hit = _hit;
    if (!owns(buffer) || hit == null || buffer!.text.text != _matches?.source)
      return null;
    return TextSelection(baseOffset: hit.start, extentOffset: hit.end);
  }

  void start(EditorBuffer buffer, {required bool returnToEditor}) {
    if (owns(buffer)) {
      if (!composing)
        query.selection = TextSelection(
          baseOffset: 0,
          extentOffset: query.text.length,
        );
      input.requestFocus();
      return;
    }
    stop();
    _owner = buffer;
    restoreFocus = returnToEditor;
    buffer.text.addListener(_rescan);
  }

  void _rescan() {
    final buffer = _owner;
    if (buffer == null) return;
    final source = buffer.text.text;
    final needle = composing ? '' : query.text;
    if (_matches?.source == source && _matches?.query == needle) return;
    _pending?.cancel();
    _hit = null;
    _index = 0;
    _matches = FileMatches(source, needle);
    _advance(initial: true);
  }

  void _advance({bool initial = false}) {
    final matches = _matches;
    if (matches == null) return;
    matches.advance();
    if (!matches.complete) {
      _pending = Timer(Duration.zero, _advance);
      if (!initial) return;
    } else if (matches.count > 0) {
      _hit = matches.at(0);
    }
    notifyListeners();
  }

  void move(int direction) {
    final matches = _matches;
    if (matches == null || !navigable || composing) return;
    _index = (_index + direction) % matches.count;
    _hit = matches.at(_index);
    notifyListeners();
  }

  void stop() {
    if (!active) return;
    _pending?.cancel();
    _pending = null;
    _owner?.text.removeListener(_rescan);
    _owner = null;
    _matches = null;
    _hit = null;
    query.clear();
    if (input.hasFocus) input.unfocus();
    notifyListeners();
  }

  @override
  void dispose() {
    _pending?.cancel();
    _owner?.text.removeListener(_rescan);
    query.dispose();
    input.dispose();
    super.dispose();
  }
}

class _FindBar extends StatelessWidget {
  const _FindBar({
    required this.search,
    required this.close,
    required this.detailed,
  });
  final bool detailed;
  final _InFileSearch search;
  final VoidCallback close;

  KeyEventResult _key(FocusNode node, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    if (search.composing) return KeyEventResult.skipRemainingHandlers;
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.escape) {
      if (event is KeyDownEvent) close();
      return KeyEventResult.handled;
    }
    if (!search.input.hasFocus ||
        (key != LogicalKeyboardKey.enter &&
            key != LogicalKeyboardKey.numpadEnter)) {
      return KeyEventResult.ignored;
    }
    final keyboard = HardwareKeyboard.instance;
    if (keyboard.isControlPressed ||
        keyboard.isMetaPressed ||
        keyboard.isAltPressed)
      return KeyEventResult.ignored;
    if (event is KeyDownEvent) search.move(keyboard.isShiftPressed ? -1 : 1);
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    return Focus(
      canRequestFocus: false,
      onKeyEvent: _key,
      child: ListenableBuilder(
        listenable: search,
        builder: (context, _) => Row(
          children: [
            const SizedBox(width: 8),
            Expanded(
              child: TextField(
                key: const ValueKey('ide.inFile.query'),
                controller: search.query,
                focusNode: search.input,
                autofocus: true,
                autocorrect: false,
                enableSuggestions: false,
                smartQuotesType: SmartQuotesType.disabled,
                smartDashesType: SmartDashesType.disabled,
                textInputAction: TextInputAction.search,
                onEditingComplete: () {},
                onSubmitted: (_) => search.move(1),
                decoration: InputDecoration(
                  isCollapsed: true,
                  border: InputBorder.none,
                  hintText: detailed ? '查找（区分大小写）' : '查找',
                ),
                style: const TextStyle(color: _ink, fontSize: 14),
              ),
            ),
            Semantics(
              label: search.status,
              liveRegion: true,
              excludeSemantics: true,
              child: Tooltip(
                message: search.status,
                child: SizedBox(
                  width: detailed ? 186 : 62,
                  child: Center(
                    child: FittedBox(
                      fit: BoxFit.scaleDown,
                      child: DefaultTextStyle(
                        style: const TextStyle(fontSize: 13, color: _muted),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Text(search.count),
                            if (detailed && search.position.isNotEmpty) ...[
                              const SizedBox(width: 12),
                              Text(search.position),
                            ],
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
            IconButton(
              key: const ValueKey('ide.inFile.previous'),
              tooltip: '上一处（Shift+Enter）',
              onPressed: search.navigable ? () => search.move(-1) : null,
              icon: const Icon(Icons.keyboard_arrow_up_rounded),
            ),
            IconButton(
              key: const ValueKey('ide.inFile.next'),
              tooltip: '下一处（Enter）',
              onPressed: search.navigable ? () => search.move(1) : null,
              icon: const Icon(Icons.keyboard_arrow_down_rounded),
            ),
            IconButton(
              key: const ValueKey('ide.inFile.close'),
              tooltip: '关闭文件内查找（Esc）',
              onPressed: close,
              icon: const Icon(Icons.close_rounded),
            ),
          ],
        ),
      ),
    );
  }
}
