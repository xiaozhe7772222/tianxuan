part of '../preview_text_action.dart';

// The viewer receives one immutable string. It has no workspace, writer,
// messenger or provider reference. Allow selection, not edits or composing.
final class _ReadOnlyText extends TextEditingController {
  _ReadOnlyText(String source)
    : super.fromValue(
        TextEditingValue(
          text: source,
          selection: const TextSelection.collapsed(offset: 0),
        ),
      );

  @override
  set value(TextEditingValue next) {
    if (next.text == text && !next.composing.isValid) super.value = next;
  }

  TextSelection? _mark;
  void mark(TextSelection? range) {
    if (_mark == range) return;
    _mark = range;
    notifyListeners();
  }

  @override
  TextSpan buildTextSpan({
    required BuildContext context,
    TextStyle? style,
    required bool withComposing,
  }) {
    final range = _mark;
    if (range == null) return TextSpan(text: text, style: style);
    return TextSpan(
      style: style,
      children: [
        TextSpan(text: range.textBefore(text)),
        TextSpan(
          text: range.textInside(text),
          style: const TextStyle(backgroundColor: Color(0xffffe49a)),
        ),
        TextSpan(text: range.textAfter(text)),
      ],
    );
  }
}

Widget _localMenu(BuildContext context, EditableTextState state) {
  final items = state.contextMenuButtonItems
      .where(
        (item) =>
            item.kind == ContextMenuButtonKind.copy ||
            item.kind == ContextMenuButtonKind.selectAll,
      )
      .toList();
  if (items.isEmpty) return const SizedBox.shrink();
  return AdaptiveTextSelectionToolbar.buttonItems(
    anchors: state.contextMenuAnchors,
    buttonItems: items,
  );
}

final class _SelectedTextView extends StatefulWidget {
  const _SelectedTextView(this.body);
  final String body;

  @override
  State<_SelectedTextView> createState() => _SelectedTextViewState();
}

final class _SelectedTextViewState extends State<_SelectedTextView> {
  late final _body = _ReadOnlyText(widget.body);
  final _document = FocusNode();
  final _input = FocusNode();
  late final _query = TextEditingController()..addListener(_refresh);
  bool _search = false;
  Object _mode = Object();
  String? _last;
  TextSelection? _hit;

  @override
  void dispose() {
    _body.dispose();
    _query.dispose();
    _input.dispose();
    _document.dispose();
    super.dispose();
  }

  bool get _current => mounted && ModalRoute.of(context)?.isCurrent == true;
  bool get _composing {
    final range = _query.value.composing;
    return range.isValid && !range.isCollapsed;
  }

  void _find() {
    if (!_current) return;
    if (!_search) {
      setState(() {
        _mode = Object();
        _search = true;
      });
    }
    _input.requestFocus();
  }

  void _refresh() {
    if (!_search || !_current) return;
    final query = _composing ? null : _query.text;
    if (query == _last) return;
    _last = query;
    _move(0);
  }

  // Literal, case-sensitive, non-overlapping matches. Bound the needle and
  // keep one hit, not a list proportional to the number of occurrences.
  void _move(int direction) {
    if (!_current || !_search) return;
    final query = _last;
    final before = _hit;
    final source = widget.body;
    TextSelection? range;
    if (query != null && query.isNotEmpty && query.length <= 256) {
      int index;
      if (direction < 0 && before != null) {
        // lastIndexOf would pick a different overlapping sequence (aa in aaaaa).
        // Replay the same forward partition until this hit, or wrap to the end.
        index = -1;
        var next = 0;
        final stop = before.start == source.indexOf(query)
            ? source.length
            : before.start;
        while (next < stop) {
          final match = source.indexOf(query, next);
          if (match < 0 || match >= stop) break;
          index = match;
          next = match + query.length;
        }
      } else {
        index = source.indexOf(query, direction == 0 ? 0 : before?.end ?? 0);
        if (index < 0 && before != null && direction != 0) {
          index = source.indexOf(query);
        }
      }
      if (index >= 0) {
        range = TextSelection(
          baseOffset: index,
          extentOffset: index + query.length,
        );
      }
    }
    setState(() => _hit = range);
    _body.mark(range);
    if (range == null) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!_current || !_search || !identical(_hit, range)) return;
      final editor = _document.context
          ?.findAncestorStateOfType<EditableTextState>();
      if (editor == null || !identical(editor.widget.controller, _body)) return;
      editor.bringIntoView(range!.extent);
      editor.bringIntoView(range.base);
    });
  }

  void _close() {
    if (!_current) return;
    if (!_search) {
      Navigator.of(context).pop();
      return;
    }
    final range = _hit;
    setState(() {
      _mode = Object();
      _search = false;
      _last = null;
      _hit = null;
    });
    _query.clear();
    _body.mark(null);
    if (range != null) _body.selection = range;
    _document.requestFocus();
  }

  VoidCallback _guard(Object mode, VoidCallback action) => () {
    if (identical(mode, _mode) && _current) action();
  };

  Widget _searchBar(Object mode) => Row(
    key: ObjectKey(mode),
    children: [
      const SizedBox(width: 12),
      Expanded(
        child: TextField(
          key: const ValueKey('preview.query'),
          controller: _query,
          focusNode: _input,
          textInputAction: TextInputAction.search,
          autocorrect: false,
          enableSuggestions: false,
          enableIMEPersonalizedLearning: false,
          smartQuotesType: SmartQuotesType.disabled,
          smartDashesType: SmartDashesType.disabled,
          decoration: const InputDecoration(
            isCollapsed: true,
            border: InputBorder.none,
            hintText: '查找（区分大小写）',
          ),
          onEditingComplete: () {},
          onSubmitted: (_) => _guard(mode, () => _move(1))(),
        ),
      ),
      if (_hit == null && _last?.isNotEmpty == true)
        Semantics(
          liveRegion: true,
          child: Text(_last!.length > 256 ? '请缩短' : '未找到'),
        ),
      IconButton(
        tooltip: '上一处',
        onPressed: _hit == null ? null : _guard(mode, () => _move(-1)),
        icon: const Icon(Icons.keyboard_arrow_up_rounded),
      ),
      IconButton(
        tooltip: '下一处',
        onPressed: _hit == null ? null : _guard(mode, () => _move(1)),
        icon: const Icon(Icons.keyboard_arrow_down_rounded),
      ),
      IconButton(
        tooltip: '关闭查找',
        onPressed: _guard(mode, _close),
        icon: const Icon(Icons.close_rounded),
      ),
    ],
  );

  @override
  Widget build(BuildContext context) {
    final height = MediaQuery.sizeOf(context).height;
    final mode = _mode;
    return PopScope<void>(
      canPop: !_search,
      onPopInvokedWithResult: (popped, _) {
        if (!popped && _search) _close();
      },
      child: CallbackShortcuts(
        bindings: {
          const SingleActivator(LogicalKeyboardKey.keyF, control: true): _find,
          const SingleActivator(LogicalKeyboardKey.keyF, meta: true): _find,
          const SingleActivator(LogicalKeyboardKey.escape): _close,
          const SingleActivator(LogicalKeyboardKey.keyS, control: true): () {},
          const SingleActivator(LogicalKeyboardKey.keyS, meta: true): () {},
        },
        child: Scaffold(
          backgroundColor: Colors.white,
          appBar: AppBar(
            backgroundColor: Colors.white,
            toolbarHeight: 48,
            automaticallyImplyLeading: false,
            titleSpacing: 0,
            title: _search
                ? _searchBar(mode)
                : Row(
                    key: ObjectKey(mode),
                    children: [
                      IconButton(
                        tooltip: '关闭只读文本',
                        onPressed: _guard(mode, _close),
                        icon: const Icon(Icons.arrow_back_rounded),
                      ),
                      const Expanded(
                        child: Text(
                          '所选文本 · 只读 · UTF-8',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 15,
                            fontWeight: FontWeight.w600,
                            color: Color(0xff23262b),
                          ),
                        ),
                      ),
                      IconButton(
                        tooltip: '查找（Ctrl+F / ⌘F）',
                        onPressed: _guard(mode, _find),
                        icon: const Icon(Icons.search_rounded),
                      ),
                    ],
                  ),
          ),
          body: SafeArea(
            child: TextField(
              key: const ValueKey('preview.text'),
              controller: _body,
              focusNode: _document,
              autofocus: true,
              readOnly: true,
              contextMenuBuilder: _localMenu,
              stylusHandwritingEnabled: false,
              enableIMEPersonalizedLearning: false,
              enableSuggestions: false,
              autocorrect: false,
              expands: true,
              minLines: null,
              maxLines: null,
              textAlignVertical: TextAlignVertical.top,
              decoration: InputDecoration(
                border: InputBorder.none,
                isCollapsed: true,
                hintText: '空文件',
                contentPadding: EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: height < 280 ? 4 : 16,
                ),
              ),
              style: const TextStyle(
                fontFamily: 'monospace',
                fontFamilyFallback: ['Roboto', 'sans-serif'],
                fontSize: 13,
                height: 1.54,
                color: Color(0xff24292f),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
