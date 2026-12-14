import 'package:flutter/material.dart';

import '../bridge/chat_bridge.dart';
import 'desk_parts.dart';
import 'knowledge_desk.dart';

export 'knowledge_desk.dart' show KnowledgeDesk;
export 'workflow_desk.dart' show WorkflowDesk;

class AgentDesk extends StatelessWidget {
  const AgentDesk({
    required this.controller,
    this.onOpenNative,
    this.externalSessions = false,
    super.key,
  });
  final ChatController controller;
  final VoidCallback? onOpenNative;

  /// Set only while a separate [SessionRail] is visible alongside this pane.
  final bool externalSessions;

  @override
  Widget build(BuildContext context) => DefaultTabController(
    length: 2,
    child: LayoutBuilder(
      builder: (context, dimensions) {
        return Column(
          children: [
            if (dimensions.maxHeight >= 132)
              TabBar(
                indicatorColor: Theme.of(context).colorScheme.primary,
                tabs: const [
                  Tab(text: '会话'),
                  Tab(text: '知识库'),
                ],
              ),
            Expanded(
              child: TabBarView(
                children: [
                  Column(
                    children: [
                      Expanded(
                        child: _SessionPane(controller, externalSessions),
                      ),
                      if (dimensions.maxHeight >= 216)
                        NativeEntry('发送／审批请打开原工作台', onOpenNative),
                    ],
                  ),
                  KnowledgeDesk(controller: controller),
                ],
              ),
            ),
          ],
        );
      },
    ),
  );
}

/// A second view of the shell-owned catalog, not a new channel or VM.
/// Mounting, filtering and resizing never open a session. Only an explicit tap
/// may request a preview; a host acknowledgement is not an optimistic update.
class SessionRail extends StatelessWidget {
  const SessionRail({required this.controller, this.onSelect, super.key});

  final ChatController controller;
  final VoidCallback? onSelect;

  Future<void> _preview(BuildContext context, SessionItem row) async {
    if (controller.sessions?.selected?.id != row.id &&
        !await controller.watchSession(row.id)) {
      if (context.mounted) deskNotice(context, '列表已变化，请重新选择。');
      return;
    }
    if (context.mounted &&
        controller.sessions?.items.any((item) => item.id == row.id) == true) {
      onSelect?.call();
    }
  }

  @override
  Widget build(BuildContext context) {
    // Avoid rebuilding or filtering the index on every transcript chunk.
    DeskCatalog<SessionItem>? catalog;
    return ListenableBuilder(
      listenable: controller,
      builder: (context, _) {
        final index = controller.sessions;
        if (index == null) {
          catalog = null;
          return pendingDesk(controller, DeskPane.sessions);
        }
        if (index.selected == null) {
          catalog = null;
          return const DeskNote(Icons.inbox_outlined, '暂无会话');
        }
        if (!identical(catalog?.index, index)) {
          catalog = DeskCatalog(
            index: index,
            noun: '会话',
            icon: _SessionPane._icon,
            caption: _SessionPane._state,
            onSelect: (row) => _preview(context, row),
          );
        }
        return catalog!;
      },
    );
  }
}

class _SessionPane extends StatelessWidget {
  const _SessionPane(this.controller, this.externalSessions);
  final ChatController controller;
  final bool externalSessions;
  static IconData _icon(SessionItem row) => switch (row.state) {
    SessionState.idle => Icons.chat_bubble_outline_rounded,
    SessionState.running => Icons.pending_outlined,
    SessionState.waitingApproval => Icons.front_hand_outlined,
    SessionState.completed => Icons.check_circle_outline,
    SessionState.failed => Icons.error_outline_rounded,
  };
  static String _state(SessionItem row) => switch (row.state) {
    SessionState.idle => '对话记录',
    SessionState.running => '运行中',
    SessionState.waitingApproval => '等待审批或回答',
    SessionState.completed => '已完成',
    SessionState.failed => '运行失败',
  };

  Future<void> _rename(BuildContext context, SessionItem row) async {
    final name = await showDialog<String>(
      context: context,
      builder: (_) => _RenameDialog(row.title),
    );
    if (name == null || !context.mounted) return;
    final ok = await controller.renameSession(row, name);
    if (!ok && context.mounted) deskNotice(context, '改名未确认，请检查当前会话后重试。');
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: controller,
    builder: (context, _) {
      final index = controller.sessions;
      if (index == null) return pendingDesk(controller, DeskPane.sessions);
      final row = index.selected;
      final transcript = controller.transcript;
      return IndexPane(
        index: index,
        externalCatalog: externalSessions,
        noun: '会话',
        icon: _icon,
        caption: _state,
        onSelect: controller.watchSession,
        trailing: row == null
            ? null
            : IconButton(
                tooltip: '重命名会话',
                onPressed: () => _rename(context, row),
                icon: const Icon(Icons.edit_outlined, size: 20),
              ),
        detail: transcript == null
            ? pendingDesk(controller, DeskPane.transcript)
            : _TranscriptView(transcript, key: ValueKey(transcript.owner)),
      );
    },
  );
}

class _RenameDialog extends StatefulWidget {
  const _RenameDialog(this.old);
  final String old;
  @override
  State<_RenameDialog> createState() => _RenameDialogState();
}

class _RenameDialogState extends State<_RenameDialog> {
  String name = '';
  @override
  Widget build(BuildContext context) {
    final valid = name.trim().isNotEmpty && name.trim().length <= 80;
    return AlertDialog(
      scrollable: true,
      title: const Text('重命名会话'),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(widget.old, maxLines: 2, overflow: TextOverflow.ellipsis),
          const SizedBox(height: 12),
          TextField(
            autofocus: true,
            maxLength: 80,
            onChanged: (value) => setState(() => name = value),
            decoration: const InputDecoration(labelText: '新标题'),
            onSubmitted: (_) {
              if (valid) Navigator.of(context).pop(name);
            },
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('取消'),
        ),
        FilledButton(
          onPressed: valid ? () => Navigator.of(context).pop(name) : null,
          child: const Text('保存'),
        ),
      ],
    );
  }
}

class _TranscriptView extends StatelessWidget {
  const _TranscriptView(this.data, {super.key});
  final Transcript data;
  @override
  Widget build(BuildContext context) {
    if (data.lines.isEmpty) {
      return const DeskNote(
        Icons.forum_outlined,
        '暂无可显示的文字',
        detail: '这里只显示用户与助手的对话正文。',
      );
    }
    return ListView.builder(
      reverse: true,
      primary: false,
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      itemCount: data.lines.length + 1,
      itemBuilder: (context, i) {
        if (i == data.lines.length) {
          return Padding(
            padding: const EdgeInsets.symmetric(vertical: 12),
            child: Text(
              data.limited ? '仅显示最近的文字记录，长文有节选' : '对话预览 · 长文有节选',
              textAlign: TextAlign.center,
              style: Theme.of(context).textTheme.labelSmall,
            ),
          );
        }
        final message = data.lines[data.lines.length - 1 - i];
        final fromUser = message.speaker == Speaker.user;
        final theme = Theme.of(context);
        final colors = theme.colorScheme;
        return Align(
          alignment: fromUser
              ? AlignmentDirectional.centerEnd
              : AlignmentDirectional.centerStart,
          child: Container(
            constraints: BoxConstraints(maxWidth: fromUser ? 520 : 700),
            margin: EdgeInsetsDirectional.only(
              start: fromUser ? 26 : 0,
              end: fromUser ? 0 : 16,
              top: 6,
              bottom: 6,
            ),
            padding: const EdgeInsets.symmetric(horizontal: 15, vertical: 12),
            decoration: BoxDecoration(
              color: fromUser
                  ? colors.primaryContainer
                  : colors.surfaceContainerLow,
              borderRadius: BorderRadiusDirectional.only(
                topStart: Radius.circular(fromUser ? 18 : 5),
                topEnd: Radius.circular(fromUser ? 5 : 18),
                bottomStart: const Radius.circular(18),
                bottomEnd: const Radius.circular(18),
              ),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  fromUser ? '我' : '天玄',
                  style: theme.textTheme.labelMedium?.copyWith(
                    fontWeight: FontWeight.w700,
                    color: fromUser
                        ? colors.onPrimaryContainer
                        : colors.primary,
                  ),
                ),
                const SizedBox(height: 5),
                SelectableText(
                  message.text,
                  style: theme.textTheme.bodyLarge?.copyWith(
                    height: 1.55,
                    color: fromUser
                        ? colors.onPrimaryContainer
                        : colors.onSurface,
                  ),
                ),
                if (message.sources.isNotEmpty)
                  ExpansionTile(
                    tilePadding: EdgeInsets.zero,
                    shape: const Border(),
                    title: Text(
                      '引用片段 (' + message.sources.length.toString() + ')',
                      style: theme.textTheme.labelLarge,
                    ),
                    children: [
                      for (final source in message.sources)
                        Padding(
                          padding: const EdgeInsets.only(bottom: 5),
                          child: ExcerptCard(source),
                        ),
                    ],
                  ),
              ],
            ),
          ),
        );
      },
    );
  }
}
