import 'package:flutter/material.dart';

import 'browser_bridge.dart';

/// Read-only mirror of the Android runtime and local OS checks. No permission launchers.
class SettingsDesk extends StatelessWidget {
  const SettingsDesk({super.key, required this.controller});

  final BrowserController controller;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: controller,
      builder: (context, _) {
        final theme = Theme.of(context);
        final colors = theme.colorScheme;
        final state = controller.environment;
        if (state == null) {
          return Center(
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(20),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(controller.offline ? '未连接到本机环境' : '正在读取本机状态'),
                  if (controller.offline)
                    TextButton(
                      onPressed: controller.retry,
                      child: const Text('重新连接'),
                    ),
                ],
              ),
            ),
          );
        }
        final percent = state.downloadPercent;
        final count = state.distros.length;
        final phase = switch (state.phase) {
          'ready' => '已就绪',
          'initializing' => percent == null ? '准备中' : '下载中 · $percent%',
          'error' => '启动异常',
          _ => '未初始化',
        };
        final mode = switch (state.mode) {
          'PROOT' => 'PRoot',
          'ROOT' => 'Root',
          'SHIZUKU' => 'Shizuku',
          _ => '未读取',
        };
        return ListView(
          key: const PageStorageKey('yaoguang-health'),
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 18),
          children: [
            Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 1000),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 4),
                      child: Text('环境体检', style: theme.textTheme.headlineSmall),
                    ),
                    const SizedBox(height: 12),
                    Container(
                      padding: const EdgeInsets.all(18),
                      decoration: BoxDecoration(
                        color: colors.surfaceContainerHigh,
                        borderRadius: BorderRadius.circular(22),
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Wrap(
                            spacing: 12,
                            runSpacing: 10,
                            crossAxisAlignment: WrapCrossAlignment.center,
                            children: [
                              Icon(
                                Icons.memory_rounded,
                                color: colors.primary,
                                size: 30,
                              ),
                              Text(mode, style: theme.textTheme.headlineSmall),
                              Text(
                                phase,
                                style: theme.textTheme.labelLarge?.copyWith(
                                  color: state.phase == 'error'
                                      ? colors.error
                                      : colors.primary,
                                ),
                              ),
                            ],
                          ),
                          if (state.phase == 'initializing') ...[
                            const SizedBox(height: 12),
                            LinearProgressIndicator(
                              value: percent == null ? null : percent / 100,
                            ),
                          ],
                          const SizedBox(height: 10),
                          Text(
                            '模式来自天玄运行配置，不代表系统已授予相应权限。',
                            style: theme.textTheme.bodySmall?.copyWith(
                              color: colors.onSurfaceVariant,
                            ),
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 16),
                    LayoutBuilder(
                      builder: (context, box) {
                        final wide =
                            box.maxWidth >= 680 &&
                            MediaQuery.textScalerOf(context).scale(14) < 22;
                        final distros = _Section(
                          title: 'Linux 发行版',
                          count: count > 0 ? '$count 套' : null,
                          children: [
                            if (count == 0)
                              Text(
                                state.phase == 'idle'
                                    ? '运行时未初始化，暂无清单'
                                    : '当前清单中没有发行版',
                                style: theme.textTheme.bodyMedium,
                              ),
                            for (final distro in state.distros)
                              _Reading(
                                title: distro.name,
                                detail: [
                                  if (distro.manager != null) distro.manager!,
                                  if (distro.bytes != null)
                                    _size(distro.bytes!),
                                ].join(' · '),
                                status: distro.active ? '当前' : '已安装',
                                highlighted: distro.active,
                              ),
                          ],
                        );
                        final permissions = _Section(
                          title: '本机权限',
                          count: '只读',
                          children: [
                            _Reading(
                              title: '应用通知',
                              status: _permission(
                                state.notifications,
                                '已开启',
                                '已关闭',
                              ),
                              highlighted: state.notifications == true,
                            ),
                            _Reading(
                              title: '悬浮窗',
                              status: _permission(state.overlay, '已允许', '未允许'),
                              highlighted: state.overlay == true,
                            ),
                            _Reading(
                              title: '电池优化',
                              status: _permission(
                                state.batteryExempt,
                                '已豁免',
                                '未豁免',
                              ),
                              highlighted: state.batteryExempt == true,
                            ),
                            Align(
                              alignment: AlignmentDirectional.centerStart,
                              child: TextButton.icon(
                                onPressed: controller.pending
                                    ? null
                                    : () async {
                                        final error = await controller
                                            .refreshPermissions();
                                        if (!context.mounted) return;
                                        ScaffoldMessenger.maybeOf(context)
                                          ?..hideCurrentSnackBar()
                                          ..showSnackBar(
                                            SnackBar(
                                              content: Text(
                                                error ?? '已重新检查本机权限',
                                              ),
                                            ),
                                          );
                                      },
                                icon: const Icon(Icons.refresh_rounded),
                                label: const Text(
                                  '重新检查',
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                ),
                              ),
                            ),
                          ],
                        );
                        if (wide) {
                          return Row(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Expanded(child: distros),
                              const SizedBox(width: 16),
                              Expanded(child: permissions),
                            ],
                          );
                        }
                        return Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            distros,
                            const SizedBox(height: 12),
                            permissions,
                          ],
                        );
                      },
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

  String _permission(bool? value, String yes, String no) => value == null
      ? '未知'
      : value
      ? yes
      : no;

  String _size(int bytes) {
    if (bytes < 1024) return '$bytes B';
    if (bytes < 1024 * 1024) return (bytes / 1024).toStringAsFixed(1) + ' KiB';
    if (bytes < 1024 * 1024 * 1024)
      return (bytes / 1048576).toStringAsFixed(1) + ' MiB';
    return (bytes / 1073741824).toStringAsFixed(1) + ' GiB';
  }
}

class _Section extends StatelessWidget {
  const _Section({required this.title, required this.children, this.count});

  final String title;
  final String? count;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Container(
      decoration: BoxDecoration(
        border: Border.all(color: theme.colorScheme.outlineVariant),
        borderRadius: BorderRadius.circular(20),
      ),
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: 10,
            runSpacing: 6,
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(title, style: theme.textTheme.titleMedium),
              if (count != null)
                Text(count!, style: theme.textTheme.labelSmall),
            ],
          ),
          const Divider(height: 24),
          ...children,
        ],
      ),
    );
  }
}

class _Reading extends StatelessWidget {
  const _Reading({
    required this.title,
    required this.status,
    this.detail = '',
    required this.highlighted,
  });

  final String title;
  final String detail;
  final String status;
  final bool highlighted;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 10),
      child: Wrap(
        spacing: 10,
        runSpacing: 6,
        alignment: WrapAlignment.spaceBetween,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(title, style: theme.textTheme.bodyLarge),
              if (detail.isNotEmpty)
                Text(
                  detail,
                  style: theme.textTheme.bodySmall?.copyWith(
                    color: colors.onSurfaceVariant,
                  ),
                ),
            ],
          ),
          Text(
            status,
            style: theme.textTheme.labelLarge?.copyWith(
              color: highlighted ? colors.primary : colors.onSurfaceVariant,
            ),
          ),
        ],
      ),
    );
  }
}
