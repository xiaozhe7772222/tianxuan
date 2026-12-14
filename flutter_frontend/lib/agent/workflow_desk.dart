import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../bridge/chat_bridge.dart';
import 'desk_parts.dart';

part 'workflow_canvas.dart';

class WorkflowDesk extends StatelessWidget {
  const WorkflowDesk({required this.controller, this.onOpenNative, super.key});
  final ChatController controller;
  final VoidCallback? onOpenNative;

  String _caption(WorkflowItem item) {
    final type = item.builtin ? '内置' : '自定义';
    final active = item.active;
    final waiting = item.pending;
    final count = item.count;
    if (waiting > 0) return '$waiting 项待审批 · $active 项运行中';
    return active > 0 ? '$active 项运行中 · $count 个节点' : '$type · $count 个节点';
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, size) => Column(
      children: [
        Expanded(
          child: ListenableBuilder(
            listenable: controller,
            builder: (context, _) {
              final data = controller.workflows;
              if (data == null)
                return pendingDesk(controller, DeskPane.workflows);
              final graph = data.graph;
              return IndexPane(
                index: data.catalog,
                noun: '工作流',
                icon: (row) => row.pending > 0
                    ? Icons.front_hand_outlined
                    : Icons.account_tree_outlined,
                caption: _caption,
                onSelect: controller.watchWorkflow,
                detail: graph == null
                    ? const DeskNote(
                        Icons.account_tree_outlined,
                        '此图无法预览',
                        detail: '请在原工作台查看完整定义。',
                      )
                    : graph.nodes.isEmpty
                    ? const DeskNote(Icons.account_tree_outlined, '此工作流暂无节点')
                    : _GraphViewer(
                        graph,
                        key: ValueKey(data.catalog.selected?.id),
                      ),
              );
            },
          ),
        ),
        if (size.maxHeight >= 200) NativeEntry('编辑、运行或审批请打开原工作台', onOpenNative),
      ],
    ),
  );
}

String _type(NodeKind type) => switch (type) {
  NodeKind.trigger => '触发器',
  NodeKind.bashCommand => '命令',
  NodeKind.processService => '进程服务',
  NodeKind.agentInference => '智能体',
  NodeKind.subagentDelegate => '子任务',
  NodeKind.tianxuanBuild => '天玄构建',
  NodeKind.conditionBranch => '条件分支',
  NodeKind.humanApproval => '人工审批',
  NodeKind.hostAction => '宿主操作',
  NodeKind.delay => '延时',
  NodeKind.setVariable => '变量',
  NodeKind.terminalOutput => '输出',
};

String _status(GraphState? state) => switch (state) {
  null => '',
  GraphState.idle => '未开始',
  GraphState.pending => '排队中',
  GraphState.running => '运行中',
  GraphState.streaming => '输出中',
  GraphState.waitingApproval => '待审批',
  GraphState.success => '成功',
  GraphState.failed => '失败',
  GraphState.skipped => '跳过',
  GraphState.cancelled => '已取消',
};

String _summary(GraphNode node) {
  final type = _type(node.kind);
  final state = _status(node.state);
  return state.isEmpty ? type : '$type · $state';
}

class _GraphViewer extends StatefulWidget {
  const _GraphViewer(this.graph, {super.key});
  final FlowGraph graph;
  @override
  State<_GraphViewer> createState() => _GraphViewerState();
}

class _GraphViewerState extends State<_GraphViewer> {
  bool _list = false;
  int _focus = 0;
  final _canvas = GlobalKey<_WorkflowCanvasState>();

  @override
  void didUpdateWidget(_GraphViewer oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_focus >= widget.graph.nodes.length) _focus = 0;
  }

  void _show(int index) {
    setState(() => _focus = index);
    final graph = widget.graph;
    final node = graph.nodes[index];
    final before = graph.edges
        .where((e) => e.$2 == index)
        .map((e) => graph.nodes[e.$1].title)
        .toList();
    final after = graph.edges
        .where((e) => e.$1 == index)
        .map((e) => graph.nodes[e.$2].title)
        .toList();
    showDialog<void>(
      context: context,
      builder: (dialog) => AlertDialog(
        scrollable: true,
        title: Text(node.title),
        content: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(_summary(node)),
            for (final section in [('前置节点', before), ('后续节点', after)])
              if (section.$2.isNotEmpty) ...[
                const SizedBox(height: 18),
                Text(section.$1, style: Theme.of(dialog).textTheme.labelLarge),
                for (final label in section.$2) Text('• ' + label),
              ],
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(dialog),
            child: const Text('关闭'),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final graph = widget.graph;
    final count = graph.nodes.length;
    return LayoutBuilder(
      builder: (context, size) {
        final list = _list || size.maxHeight < 105;
        return Column(
          children: [
            if (size.maxHeight >= 105)
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 6),
                child: Row(
                  children: [
                    Expanded(
                      child: Padding(
                        padding: const EdgeInsets.only(left: 8),
                        child: Text(
                          list ? '节点列表' : '只读画布',
                          style: Theme.of(context).textTheme.labelLarge,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                    ),
                    if (!list) ...[
                      IconButton(
                        tooltip: '适应全图',
                        onPressed: () => _canvas.currentState?.fit(),
                        icon: const Icon(Icons.fit_screen_outlined),
                      ),
                      IconButton(
                        tooltip: '聚焦节点',
                        onPressed: () =>
                            _canvas.currentState?.focusNode(_focus),
                        icon: const Icon(Icons.center_focus_strong_outlined),
                      ),
                    ],
                    IconButton(
                      tooltip: list ? '显示画布' : '显示节点列表',
                      icon: Icon(
                        list
                            ? Icons.account_tree_outlined
                            : Icons.view_list_outlined,
                      ),
                      onPressed: () => setState(() => _list = !_list),
                    ),
                  ],
                ),
              ),
            Expanded(
              child: list
                  ? ListView.builder(
                      primary: false,
                      itemCount: count,
                      itemBuilder: (context, i) {
                        final node = graph.nodes[i];
                        return ListTile(
                          leading: Text((i + 1).toString().padLeft(2, '0')),
                          title: Text(
                            node.title,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                          ),
                          subtitle: Text(_summary(node)),
                          onTap: () => _show(i),
                        );
                      },
                    )
                  : LayoutBuilder(
                      builder: (context, constraints) => _WorkflowCanvas(
                        key: _canvas,
                        graph: graph,
                        size: constraints.biggest,
                        focus: _focus,
                        onSelect: _show,
                      ),
                    ),
            ),
          ],
        );
      },
    );
  }
}
