import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../bridge/workspace_bridge.dart';

part 'workspace_editor.dart';

/// The shell owns the controller, so switching panes never discards a pending draft.
class WorkspaceDesk extends StatelessWidget {
  const WorkspaceDesk({
    super.key,
    required this.controller,
    this.onNativeWorkspace,
  });
  final WorkspaceController controller;
  final VoidCallback? onNativeWorkspace;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: controller,
    builder: (context, _) {
      final state = controller.state;
      final document = state.preview;
      final recovery = controller.recoveredText != null;
      return Material(
        color: Colors.transparent,
        child: LayoutBuilder(
          builder: (context, box) {
            final condensed = box.maxHeight < 200;
            if (box.maxHeight < 60 || box.maxWidth < 170)
              return const SizedBox.shrink();
            return Column(
              children: [
                _LocationBar(
                  controller: controller,
                  condensed: condensed,
                  onNativeWorkspace: onNativeWorkspace,
                ),
                SizedBox(
                  height: 2,
                  child: state.busy
                      ? const LinearProgressIndicator(minHeight: 2)
                      : const Divider(height: 1),
                ),
                if (!condensed && state.error != null)
                  _IssueBanner(
                    message: state.error!,
                    maxHeight: box.maxHeight * .32,
                  ),
                Expanded(
                  child: recovery
                      ? _RecoveredDraft(controller: controller)
                      : document != null
                      ? _Editor(
                          key: ValueKey(document.id),
                          controller: controller,
                          document: document,
                        )
                      : _Explorer(
                          controller: controller,
                          onNativeWorkspace: onNativeWorkspace,
                        ),
                ),
              ],
            );
          },
        ),
      );
    },
  );
}

class _LocationBar extends StatelessWidget {
  const _LocationBar({
    required this.controller,
    required this.condensed,
    this.onNativeWorkspace,
  });
  final WorkspaceController controller;
  final bool condensed;
  final VoidCallback? onNativeWorkspace;

  @override
  Widget build(BuildContext context) {
    final state = controller.state;
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final file = state.preview;
    final title =
        file?.name ?? state.folders.lastOrNull ?? state.project?.name ?? '我的项目';
    final detail = state.project == null
        ? '${state.projects.length} 个项目'
        : file == null && state.folders.isEmpty
        ? '${state.project!.typeLabel} · ${state.project!.shared ? "共享目录" : "应用目录"}'
        : [
            state.project!.name,
            ...(file == null
                ? state.folders.take(state.folders.length - 1)
                : state.folders),
            if (file != null) (controller.dirty ? '未保存' : 'UTF-8'),
          ].join('  /  ');
    final busy = state.busy;
    final recover = controller.recoveredText != null;
    return SizedBox(
      height: condensed ? 48 : 64,
      child: Padding(
        padding: const EdgeInsetsDirectional.only(start: 4, end: 4),
        child: Row(
          children: [
            if (state.canGoBack && !recover)
              IconButton(
                tooltip: '返回上一级',
                onPressed: busy ? null : () => _back(context, controller),
                icon: const Icon(Icons.arrow_back_rounded),
              )
            else
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 10),
                child: Icon(Icons.folder_open_rounded, color: colors.primary),
              ),
            Expanded(
              child: Column(
                mainAxisAlignment: MainAxisAlignment.center,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Flexible(
                    child: Text(
                      recover ? '保留的草稿' : title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: theme.textTheme.titleSmall,
                    ),
                  ),
                  if (!condensed)
                    Flexible(
                      child: Text(
                        recover ? '原项目已不可用' : detail,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: theme.textTheme.labelSmall?.copyWith(
                          color: controller.dirty
                              ? colors.primary
                              : colors.onSurfaceVariant,
                        ),
                      ),
                    ),
                ],
              ),
            ),
            if (condensed && state.error != null)
              IconButton(
                tooltip: state.error,
                icon: Icon(Icons.info_outline_rounded, color: colors.error),
                onPressed: () => _showIssue(context, state.error!),
              ),
            if (file != null && !recover) ...[
              if (controller.dirty)
                IconButton(
                  tooltip: '复制草稿',
                  onPressed: () => _copy(context, controller.draftText!),
                  icon: const Icon(Icons.copy_rounded),
                ),
              IconButton(
                tooltip: '保存到原文件',
                onPressed: !controller.dirty || busy
                    ? null
                    : () => _save(context, controller, file.id),
                icon: Icon(
                  Icons.save_outlined,
                  color: controller.dirty && !busy ? colors.primary : null,
                ),
              ),
            ] else if (!recover) ...[
              if (state.project == null &&
                  state.projects.isNotEmpty &&
                  onNativeWorkspace != null)
                IconButton(
                  tooltip: '在原工作台新建或导入',
                  onPressed: busy ? null : onNativeWorkspace,
                  icon: const Icon(Icons.create_new_folder_outlined),
                ),
              IconButton(
                tooltip: '刷新列表',
                onPressed: busy ? null : controller.refresh,
                icon: const Icon(Icons.refresh_rounded),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

class _Explorer extends StatelessWidget {
  const _Explorer({required this.controller, this.onNativeWorkspace});
  final WorkspaceController controller;
  final VoidCallback? onNativeWorkspace;

  @override
  Widget build(BuildContext context) {
    final state = controller.state;
    final projects = state.project == null;
    final length = projects ? state.projects.length : state.entries.length;
    final paginated = state.page > 0 || state.hasNext;
    if (length == 0 && !paginated) {
      if (state.busy) return const SizedBox.shrink();
      return _NoItems(
        title: state.error != null
            ? '请刷新后重试'
            : projects
            ? '还没有项目'
            : '没有可用文件',
        caption: projects ? '在原工作台新建或导入项目，返回后即可在这里打开。' : '这里只显示可进入的文件夹和普通文件。',
        onNativeWorkspace: projects ? onNativeWorkspace : null,
      );
    }
    final colors = Theme.of(context).colorScheme;
    return ListView.builder(
      primary: false,
      key: ValueKey((state.project?.id, state.folders.join('/'), state.page)),
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 8),
      itemCount: length + (paginated ? 1 : 0),
      itemBuilder: (context, i) {
        if (i == length) {
          return Row(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              IconButton(
                tooltip: '上一页',
                icon: const Icon(Icons.chevron_left),
                onPressed: state.busy || state.page == 0
                    ? null
                    : controller.previous,
              ),
              Flexible(
                child: Text(
                  '第 ${state.page + 1} 页',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
              IconButton(
                tooltip: '下一页',
                icon: const Icon(Icons.chevron_right),
                onPressed: state.busy || !state.hasNext
                    ? null
                    : controller.next,
              ),
            ],
          );
        }
        if (projects) {
          final project = state.projects[i];
          return _Row(
            key: ValueKey(project.id),
            label: project.name,
            icon: project.shared
                ? Icons.folder_shared_outlined
                : Icons.folder_outlined,
            color: colors.primary,
            note: '${project.typeLabel} · ${project.shared ? "共享目录" : "应用目录"}',
            onTap: state.busy ? null : () => controller.select(project.id),
          );
        }
        final entry = state.entries[i];
        final directory = entry.isDirectory;
        return _Row(
          key: ValueKey(entry.id),
          label: entry.name,
          icon: directory ? Icons.folder_rounded : Icons.description_outlined,
          color: directory ? colors.tertiary : colors.secondary,
          note: directory ? '文件夹' : _size(entry.sizeBytes),
          onTap: state.busy ? null : () => controller.open(entry.id),
        );
      },
    );
  }
}

String _size(int bytes) {
  if (bytes < 1024) return '$bytes B';
  if (bytes < 1024 * 1024) return '${(bytes / 1024).toStringAsFixed(1)} KiB';
  return '${(bytes / (1024 * 1024)).toStringAsFixed(1)} MiB';
}

class _Row extends StatelessWidget {
  const _Row({
    super.key,
    required this.label,
    required this.note,
    required this.icon,
    required this.color,
    required this.onTap,
  });

  final String label;
  final String note;
  final IconData icon;
  final Color color;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    return InkWell(
      borderRadius: BorderRadius.circular(12),
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 10),
        child: Row(
          children: [
            DecoratedBox(
              decoration: BoxDecoration(
                color: colors.surfaceContainerHigh,
                borderRadius: BorderRadius.circular(11),
              ),
              child: Padding(
                padding: const EdgeInsets.all(9),
                child: Icon(icon, color: color, size: 20),
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: theme.textTheme.titleSmall,
                  ),
                  const SizedBox(height: 2),
                  Text(
                    note,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: theme.textTheme.bodySmall?.copyWith(
                      color: colors.onSurfaceVariant,
                    ),
                  ),
                ],
              ),
            ),
            Icon(
              Icons.chevron_right_rounded,
              size: 18,
              color: colors.onSurfaceVariant,
            ),
          ],
        ),
      ),
    );
  }
}

class _NoItems extends StatelessWidget {
  const _NoItems({
    required this.title,
    required this.caption,
    this.onNativeWorkspace,
  });
  final String title;
  final String caption;
  final VoidCallback? onNativeWorkspace;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    return Center(
      child: SingleChildScrollView(
        primary: false,
        padding: const EdgeInsets.all(18),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 380),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(Icons.folder_open_rounded, size: 46, color: colors.primary),
              const SizedBox(height: 16),
              Text(
                title,
                style: theme.textTheme.titleMedium,
                textAlign: TextAlign.center,
              ),
              const SizedBox(height: 6),
              Text(
                caption,
                textAlign: TextAlign.center,
                style: theme.textTheme.bodyMedium?.copyWith(
                  color: colors.onSurfaceVariant,
                  height: 1.6,
                ),
              ),
              if (onNativeWorkspace != null) ...[
                const SizedBox(height: 20),
                FilledButton.tonal(
                  onPressed: onNativeWorkspace,
                  child: const Text('打开原工作台', textAlign: TextAlign.center),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class _IssueBanner extends StatelessWidget {
  const _IssueBanner({required this.message, required this.maxHeight});
  final String message;
  final double maxHeight;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Semantics(
      liveRegion: true,
      child: Container(
        width: double.infinity,
        constraints: BoxConstraints(maxHeight: maxHeight),
        color: colors.errorContainer,
        child: SingleChildScrollView(
          primary: false,
          padding: const EdgeInsets.symmetric(vertical: 10, horizontal: 16),
          child: Text(
            message,
            style: Theme.of(context).textTheme.bodySmall
                ?.copyWith(color: colors.onErrorContainer),
          ),
        ),
      ),
    );
  }
}
