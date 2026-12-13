part of 'ide_shell.dart';

class _DraftPanel extends StatefulWidget {
  const _DraftPanel({required this.buffer, required this.visible});
  final EditorBuffer? buffer;
  final bool visible;

  @override
  State<_DraftPanel> createState() => _DraftPanelState();
}

class _DraftPanelState extends State<_DraftPanel> {
  Timer? _timer;
  String? _seen;
  String? _base;
  DraftComparison? _result;

  @override
  void initState() {
    super.initState();
    _attach();
  }

  void _detach(EditorBuffer? buffer) {
    _timer?.cancel();
    buffer?.text.removeListener(_onText);
    _seen = null;
    _base = null;
    _result = null;
  }

  void _attach() {
    final buffer = widget.buffer;
    if (!widget.visible || buffer == null || !buffer.ready) return;
    _base = buffer.savedText!;
    _seen = buffer.text.text;
    _result = DraftComparison.between(_base!, _seen!);
    buffer.text.addListener(_onText);
  }

  @override
  void didUpdateWidget(_DraftPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.buffer != widget.buffer ||
        oldWidget.visible != widget.visible ||
        _base != widget.buffer?.savedText) {
      _detach(oldWidget.buffer);
      _attach();
    }
  }

  void _onText() {
    final draft = widget.buffer!.text.text;
    if (draft == _seen) return;
    _seen = draft;
    _timer?.cancel();
    if (_result != null) setState(() => _result = null);
    _timer = Timer(const Duration(milliseconds: 160), () {
      if (!mounted || !widget.visible || _base == null) return;
      setState(() => _result = DraftComparison.between(_base!, draft));
    });
  }

  @override
  void dispose() {
    _detach(widget.buffer);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final result = _result;
    final rows = result?.withContext() ?? const <DraftLine?>[];
    final message = widget.buffer?.ready != true
        ? '请先打开文本文件'
        : result == null
        ? '正在比较…'
        : result.limit ?? (rows.isEmpty ? '草稿与上次读取或保存的内容一致' : null);
    return KeyedSubtree(
      key: const ValueKey('ide.draftView'),
      child: CustomScrollView(
        key: ObjectKey(widget.buffer),
        slivers: [
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.fromLTRB(14, 12, 14, 10),
              child: Row(
                children: [
                  Expanded(
                    child: Text(
                      widget.buffer?.path ?? '草稿对比',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        fontSize: 14,
                        color: _ink,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                  if (result != null && rows.isNotEmpty) ...[
                    const SizedBox(width: 8),
                    Flexible(
                      child: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Text(
                              '+' + result.added.toString(),
                              style: const TextStyle(color: Color(0xff146338)),
                            ),
                            const SizedBox(width: 8),
                            Text(
                              '−' + result.removed.toString(),
                              style: const TextStyle(color: Color(0xff9e302e)),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ],
                ],
              ),
            ),
          ),
          const SliverToBoxAdapter(
            child: Padding(
              padding: EdgeInsets.fromLTRB(14, 0, 14, 10),
              child: Text(
                '上次读取或保存 → 当前草稿（非 Git）',
                style: TextStyle(fontSize: 12, color: _muted),
              ),
            ),
          ),
          const SliverToBoxAdapter(child: Divider(height: 1, color: _border)),
          if (message != null)
            SliverFillRemaining(
              hasScrollBody: false,
              child: Center(child: Text(message, textAlign: TextAlign.center)),
            )
          else
            SliverList.builder(
              itemCount: rows.length,
              itemBuilder: (context, index) {
                final line = rows[index];
                if (line == null) {
                  return const ColoredBox(
                    color: _side,
                    child: Center(
                      child: Text(
                        '⋯',
                        semanticsLabel: '省略未修改的行',
                        style: TextStyle(color: _muted),
                      ),
                    ),
                  );
                }
                return _DraftRow(line: line);
              },
            ),
        ],
      ),
    );
  }
}

class _DraftRow extends StatelessWidget {
  const _DraftRow({required this.line});
  final DraftLine line;

  @override
  Widget build(BuildContext context) {
    final (prefix, color, background) = switch (line.kind) {
      DraftEdit.insertion => (
        '+',
        const Color(0xff185c39),
        const Color(0xffeaf7f0),
      ),
      DraftEdit.deletion => (
        '−',
        const Color(0xff932f2f),
        const Color(0xfffceeed),
      ),
      DraftEdit.context => (' ', _ink, Colors.white),
    };
    final raw = line.raw;
    final ending = raw.endsWith('\r\n')
        ? 2
        : raw.endsWith('\n')
        ? 1
        : 0;
    final code = raw.substring(0, raw.length - ending);
    return ColoredBox(
      color: background,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
        child: DefaultTextStyle(
          style: TextStyle(
            fontSize: 13,
            fontFamily: 'monospace',
            fontFamilyFallback: const ['Roboto', 'sans-serif'],
            color: color,
            height: 1.5,
          ),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (final number in [line.before, line.after])
                SizedBox(
                  width: 36,
                  child: Text(
                    number?.toString() ?? '',
                    textAlign: TextAlign.end,
                    style: const TextStyle(color: _muted, fontSize: 11),
                  ),
                ),
              const SizedBox(width: 8),
              SizedBox(width: 16, child: Text(prefix)),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(code, textDirection: TextDirection.ltr),
                    if (ending != 1)
                      Text(
                        ending == 2 ? 'CRLF' : '文件末尾无换行',
                        style: const TextStyle(fontSize: 11, color: _muted),
                      ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
