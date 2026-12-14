import 'package:material_ui/material_ui.dart';

import 'session_budget.dart';

/// A local what-if calculator. The only shell state it needs is visibility.
final class SessionBudgetPanel extends StatefulWidget {
  const SessionBudgetPanel({super.key, required this.visible})
    : _run = SessionBudget.android;

  @visibleForTesting
  const SessionBudgetPanel.withRunner(
    this._run, {
    super.key,
    required this.visible,
  });

  final bool visible;
  final SessionBudget Function(BudgetInput) _run;

  @override
  State<SessionBudgetPanel> createState() => _SessionBudgetPanelState();
}

class _SessionBudgetPanelState extends State<SessionBudgetPanel>
    with WidgetsBindingObserver {
  final _scroll = ScrollController(keepScrollOffset: false);
  final _window = TextEditingController(text: '16384');
  final _ratio = TextEditingController(text: '90');
  var _reserve = BudgetReserve.chat;
  ModalRoute<dynamic>? _route;
  var _ticket = Object();
  bool _pending = false;
  String? _report;

  // A composing edit, even without a change in text, invalidates a preview.
  // Moving the caret alone does not.
  (String, TextRange, String, TextRange) get _fields => (
    _window.text,
    _window.value.composing,
    _ratio.text,
    _ratio.value.composing,
  );
  late (String, TextRange, String, TextRange) _last;

  bool get _active =>
      mounted &&
      widget.visible &&
      _route?.isCurrent == true &&
      WidgetsBinding.instance.lifecycleState == AppLifecycleState.resumed;

  BudgetInput? get _input {
    for (final field in [_window, _ratio]) {
      final range = field.value.composing;
      if (range.isValid && !range.isCollapsed) return null;
    }
    return SessionBudget.parse(_window.text, _ratio.text, _reserve);
  }

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _last = _fields;
    _window.addListener(_edited);
    _ratio.addListener(_edited);
  }

  void _retire() {
    _ticket = Object();
    _pending = false;
    _report = null;
  }

  void _edited() {
    if (_last == _fields) return;
    _last = _fields;
    setState(_retire);
  }

  @override
  void didUpdateWidget(SessionBudgetPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.visible != oldWidget.visible || widget._run != oldWidget._run) {
      _retire();
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final next = ModalRoute.of(context);
    if (next != _route || next?.isCurrent != true) _retire();
    _route = next;
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (mounted) setState(_retire);
  }

  @override
  void dispose() {
    _retire();
    WidgetsBinding.instance.removeObserver(this);
    _scroll.dispose();
    _window.dispose();
    _ratio.dispose();
    super.dispose();
  }

  static String _describe(SessionBudget result) {
    final value = result.allowance;
    if (value == null) return result.issue!.message;
    if (value < 0) return '预留超出预算：${-value} tokens';
    return '预计可留给历史：$value tokens';
  }

  // One tap, one frame to observe same-frame navigation/edits, at most one
  // synchronous scalar call. Invalidating A -> B -> A still retires the tap.
  void _estimate(Object ticket, BudgetInput input) {
    if (!_active || _pending || ticket != _ticket || input != _input) return;
    final request = Object();
    setState(() {
      _ticket = request;
      _pending = true;
      _report = null;
    });
    bool current() =>
        _active && _pending && request == _ticket && input == _input;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!current()) return;
      String report;
      try {
        report = _describe(widget._run(input));
      } on Object {
        report = BudgetIssue.failed.message;
      }
      if (!current()) return;
      setState(() {
        _retire();
        _report = report;
      });
      // With the keyboard up the report may be just below the button.
      // Reveal it inside this pane only, not in the editor or a later visit.
      final published = _ticket;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!_active || published != _ticket || !_scroll.hasClients) return;
        final position = _scroll.position;
        if (position.extentAfter > 0) _scroll.jumpTo(position.maxScrollExtent);
      });
    });
  }

  Widget _field(String name, String label, TextEditingController controller) =>
      Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(label),
          const SizedBox(height: 4),
          Semantics(
            label: label,
            child: TextField(
              key: ValueKey('preview.budget.$name'),
              controller: controller,
              keyboardType: TextInputType.number,
              // Don't let a single-line filter silently remove a pasted LF.
              minLines: 1,
              maxLines: 2,
              autocorrect: false,
              enableSuggestions: false,
              enableIMEPersonalizedLearning: false,
              decoration: const InputDecoration(
                border: OutlineInputBorder(),
                isDense: true,
              ),
            ),
          ),
        ],
      );

  @override
  Widget build(BuildContext context) {
    final ticket = _ticket;
    final input = _input;
    return SingleChildScrollView(
      primary: false,
      controller: _scroll,
      padding: const EdgeInsets.all(16),
      child: Align(
        alignment: Alignment.topCenter,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 520),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text('本地会话预算预检', style: Theme.of(context).textTheme.titleLarge),
              const SizedBox(height: 8),
              const Text('仅估算历史可用空间，不读取或发送对话，不保存设置，不启用工具。结果不是服务商限额或实际用量。'),
              const SizedBox(height: 16),
              _field('window', '上下文窗口（4000 至 2000000 tokens）', _window),
              const SizedBox(height: 12),
              _field('ratio', '折叠阈值（10 至 100，整数百分比）', _ratio),
              const SizedBox(height: 12),
              Wrap(
                spacing: 8,
                runSpacing: 4,
                children: [
                  for (final option in BudgetReserve.values)
                    ChoiceChip(
                      key: ValueKey('preview.budget.${option.name}'),
                      label: Text(
                        option == BudgetReserve.chat ? '纯聊天' : '预留协议',
                      ),
                      selected: _reserve == option,
                      onSelected: (selected) {
                        if (!_active || !selected || option == _reserve) return;
                        setState(() {
                          _retire();
                          _reserve = option;
                        });
                      },
                    ),
                ],
              ),
              const SizedBox(height: 8),
              Text(
                '假设开启折叠，系统、摘要和召回内容均为空。输出预留 8192 tokens。'
                '${_reserve == BudgetReserve.protocol ? "另为工具协议预留 6700 tokens。" : "不预留工具协议。"}',
              ),
              const SizedBox(height: 12),
              FilledButton(
                key: const ValueKey('preview.budget.run'),
                onPressed: !_active || _pending || input == null
                    ? null
                    : () => _estimate(ticket, input),
                child: const Text('估算历史预算', textAlign: TextAlign.center),
              ),
              const SizedBox(height: 8),
              if (input == null || _report != null)
                Semantics(
                  liveRegion: true,
                  child: Text(
                    input == null ? BudgetIssue.invalid.message : _report!,
                    key: const ValueKey('preview.budget.report'),
                    style: const TextStyle(fontWeight: FontWeight.w600),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}
