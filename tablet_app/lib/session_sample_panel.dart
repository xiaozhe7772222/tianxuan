import 'package:flutter/foundation.dart' show listEquals;
import 'package:material_ui/material_ui.dart';

import 'session_budget_panel.dart';
import 'session_sample.dart';

/// The host passes visibility only. No workspace, composer, runtime or session
/// handle is available here. The existing budget calculator stays the default.
final class SessionPreviewPane extends StatefulWidget {
  const SessionPreviewPane({super.key, required this.visible})
    : _read = SampleReport.android,
      _catalog = ChatSample.values;

  @visibleForTesting
  SessionPreviewPane.withReader(
    this._read, {
    super.key,
    required this.visible,
    Iterable<ChatSample> catalog = ChatSample.values,
  }) : _catalog = List.unmodifiable(catalog.toSet());

  final bool visible;
  final SampleReport Function(ChatSample) _read;
  final List<ChatSample> _catalog;

  @override
  State<SessionPreviewPane> createState() => _SessionPreviewPaneState();
}

class _SessionPreviewPaneState extends State<SessionPreviewPane>
    with WidgetsBindingObserver {
  final _query = TextEditingController();
  String _lastQuery = '';
  ModalRoute<dynamic>? _route;
  bool _samples = false;
  bool _pending = false;
  Object _ticket = Object();
  ChatSample? _selected;
  SampleView? _view;
  SampleIssue? _issue;

  bool get _active =>
      mounted &&
      widget.visible &&
      _route?.isCurrent == true &&
      WidgetsBinding.instance.lifecycleState == AppLifecycleState.resumed;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _query.addListener(_edited);
  }

  // Returning to the list keeps the filter, never a previous detail frame.
  void _retire() {
    _ticket = Object();
    _pending = false;
    _selected = null;
    _view = null;
    _issue = null;
  }

  void _edited() {
    if (_lastQuery == _query.text) return;
    _lastQuery = _query.text;
    setState(_retire);
  }

  @override
  void didUpdateWidget(SessionPreviewPane oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.visible != oldWidget.visible ||
        widget._read != oldWidget._read ||
        !listEquals(widget._catalog, oldWidget._catalog)) {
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
    _query.dispose();
    super.dispose();
  }

  // Defer one frame so a same-frame filter edit, pane change or cover wins.
  // No native calls on search, build, return, resume or failed reads.
  void _open(Object ticket, ChatSample sample) {
    if (!_active ||
        !_samples ||
        _pending ||
        ticket != _ticket ||
        _selected != null ||
        !widget._catalog.contains(sample) ||
        !sample.matches(_query.text)) {
      return;
    }
    final request = Object();
    setState(() {
      _ticket = request;
      _pending = true;
    });
    bool current() => _active && _samples && _pending && _ticket == request;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!current()) return;
      SampleView? view;
      SampleIssue? issue;
      try {
        final report = widget._read(sample);
        if (report.view?.sample == sample) {
          view = report.view;
        } else {
          issue = report.issue ?? SampleIssue.unexpected;
        }
      } on Object {
        issue = SampleIssue.failed;
      }
      if (!current()) return;
      setState(() {
        _retire();
        _selected = sample;
        _view = view;
        _issue = issue;
      });
    });
  }

  Widget _tab(bool samples) => ChoiceChip(
    key: ValueKey('preview.samples.${samples ? "list" : "budget"}'),
    label: Text(samples ? '合成会话' : '预算预检'),
    selected: _samples == samples,
    onSelected: !_active
        ? null
        : (selected) {
            if (!_active || !selected || samples == _samples) return;
            setState(() {
              _retire();
              _samples = samples;
            });
          },
  );

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, bounds) => Column(
      children: [
        // In a short split pane keep both the tabs and body scrollable.
        ConstrainedBox(
          constraints: BoxConstraints(maxHeight: bounds.maxHeight * .4),
          child: SingleChildScrollView(
            primary: false,
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            child: Wrap(spacing: 8, children: [_tab(false), _tab(true)]),
          ),
        ),
        Expanded(
          child: Stack(
            fit: StackFit.expand,
            children: [
              Offstage(
                offstage: _samples,
                child: ExcludeFocus(
                  excluding: _samples,
                  child: TickerMode(
                    enabled: !_samples,
                    child: SessionBudgetPanel(
                      visible: widget.visible && !_samples,
                    ),
                  ),
                ),
              ),
              if (_samples) _browser(context),
            ],
          ),
        ),
      ],
    ),
  );

  Widget _browser(BuildContext context) {
    final selected = _selected;
    final ticket = _ticket;
    final heading = Theme.of(context).textTheme.titleLarge;
    return SingleChildScrollView(
      primary: false,
      key: ValueKey(selected),
      padding: const EdgeInsets.all(16),
      child: Align(
        alignment: Alignment.topCenter,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 520),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (selected != null)
                Align(
                  alignment: Alignment.centerLeft,
                  child: TextButton.icon(
                    key: const ValueKey('preview.samples.back'),
                    onPressed: !_active
                        ? null
                        : () {
                            if (_active && ticket == _ticket) setState(_retire);
                          },
                    icon: const Icon(Icons.arrow_back_rounded),
                    label: const Text('返回列表'),
                  ),
                ),
              Text(selected?.title ?? '只读示例会话', style: heading),
              const SizedBox(height: 8),
              const Text('仅展示合成消息的类型和状态。没有真实对话，不运行工具。'),
              const SizedBox(height: 16),
              if (selected == null)
                ..._list(ticket)
              else if (_view case final view?) ...[
                for (final row in view.rows) _message(context, view, row),
              ] else
                Semantics(
                  liveRegion: true,
                  child: Text(
                    _issue!.message,
                    key: const ValueKey('preview.samples.issue'),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }

  List<Widget> _list(Object ticket) {
    if (widget._catalog.isEmpty) return [const Text('暂无示例会话。')];
    final matches = widget._catalog
        .where((sample) => sample.matches(_query.text))
        .toList();
    return [
      TextField(
        key: const ValueKey('preview.samples.query'),
        controller: _query,
        enabled: _active,
        autocorrect: false,
        enableSuggestions: false,
        enableIMEPersonalizedLearning: false,
        decoration: InputDecoration(
          border: const OutlineInputBorder(),
          labelText: '按标题筛选',
          prefixIcon: const Icon(Icons.search_rounded),
          suffixIcon: _query.text.isEmpty
              ? null
              : IconButton(
                  key: const ValueKey('preview.samples.clear'),
                  tooltip: '清除筛选',
                  icon: const Icon(Icons.close_rounded),
                  onPressed: !_active
                      ? null
                      : () {
                          if (_active && ticket == _ticket) _query.clear();
                        },
                ),
        ),
      ),
      const SizedBox(height: 12),
      if (matches.isEmpty) const Text('没有匹配的会话标题。'),
      for (final sample in matches)
        Padding(
          padding: const EdgeInsets.only(bottom: 8),
          child: OutlinedButton(
            key: ValueKey('preview.samples.open.${sample.id}'),
            onPressed: !_active || _pending
                ? null
                : () => _open(ticket, sample),
            style: OutlinedButton.styleFrom(
              alignment: Alignment.centerLeft,
              padding: const EdgeInsets.all(16),
            ),
            child: Text(sample.title),
          ),
        ),
    ];
  }

  Widget _message(BuildContext context, SampleView view, SampleRow row) {
    final role = switch (row.role) {
      SampleRole.user => '用户消息',
      SampleRole.tool => '工具调用',
      SampleRole.subagent => '子代理调用',
    };
    final status = switch (row.phase) {
      null => '不含正文',
      SamplePhase.running => '进行中',
      SamplePhase.waiting => '等待中',
      SamplePhase.unknown => '结果未知，待核验',
      SamplePhase.success => '成功',
    };
    return Card.outlined(
      key: ValueKey('preview.samples.row.${row.source}'),
      margin: const EdgeInsets.only(bottom: 8),
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              '${row.source + 1} · $role',
              style: Theme.of(context).textTheme.titleMedium,
            ),
            const SizedBox(height: 4),
            Text(status),
            if (view.prompt == row.source) const Text('本轮起点'),
            if (view.latest == row.source) const Text('最近的进行中调用'),
            if (row.result case final index?) Text('对应第 ${index + 1} 条原始记录的回执'),
          ],
        ),
      ),
    );
  }
}
