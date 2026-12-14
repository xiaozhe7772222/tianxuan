import 'package:flutter/material.dart';

import '../bridge/chat_bridge.dart';

class DeskNote extends StatelessWidget {
  const DeskNote(this.icon, this.message, {this.detail, this.retry, super.key});
  final IconData icon;
  final String message;
  final String? detail;
  final VoidCallback? retry;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(20),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 30, color: theme.colorScheme.primary),
            const SizedBox(height: 12),
            Text(
              message,
              style: theme.textTheme.titleMedium,
              textAlign: TextAlign.center,
            ),
            if (detail != null)
              Padding(
                padding: const EdgeInsets.only(top: 6),
                child: Text(
                  detail!,
                  textAlign: TextAlign.center,
                  style: theme.textTheme.bodySmall,
                ),
              ),
            if (retry != null)
              TextButton.icon(
                onPressed: retry,
                icon: const Icon(Icons.refresh),
                label: const Text('重新连接'),
              ),
          ],
        ),
      ),
    );
  }
}

Widget pendingDesk(ChatController controller, DeskPane pane) {
  final label = switch (pane) {
    DeskPane.sessions => '会话列表',
    DeskPane.transcript => '对话内容',
    DeskPane.documents => '知识库',
    DeskPane.workflows => '工作流',
  };
  if (controller.failed(pane)) {
    return DeskNote(
      Icons.link_off_rounded,
      label + '暂不可用',
      detail: '请在已连接的天玄工作台中重试。',
      retry: controller.retry,
    );
  }
  return Center(child: CircularProgressIndicator(semanticsLabel: '正在读取$label'));
}

void deskNotice(BuildContext context, String message) {
  final bar = ScaffoldMessenger.maybeOf(context);
  bar?.hideCurrentSnackBar();
  bar?.showSnackBar(SnackBar(content: Text(message)));
}

class ExcerptCard extends StatelessWidget {
  const ExcerptCard(this.source, {super.key});
  final Excerpt source;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Material(
      color: theme.colorScheme.surfaceContainer,
      borderRadius: BorderRadius.circular(14),
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                Icon(
                  Icons.format_quote_rounded,
                  size: 20,
                  color: theme.colorScheme.primary,
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    source.title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: theme.textTheme.labelLarge,
                  ),
                ),
              ],
            ),
            Text(
              '片段 ' + (source.index + 1).toString(),
              style: theme.textTheme.labelSmall?.copyWith(
                color: theme.colorScheme.onSurfaceVariant,
              ),
            ),
            const SizedBox(height: 8),
            SelectableText(
              source.text,
              style: theme.textTheme.bodyMedium?.copyWith(height: 1.55),
            ),
          ],
        ),
      ),
    );
  }
}

/// Persistent on wide panes, searchable as a bottom sheet on phones and pins.
class IndexPane<T extends DeskItem> extends StatelessWidget {
  const IndexPane({
    required this.index,
    required this.noun,
    required this.detail,
    required this.icon,
    required this.caption,
    required this.onSelect,
    this.externalCatalog = false,
    this.trailing,
    super.key,
  });
  final DeskSelection<T> index;
  final String noun;
  final Widget detail;
  final IconData Function(T) icon;
  final String Function(T) caption;
  final Future<bool> Function(String) onSelect;
  final bool externalCatalog;
  final Widget? trailing;

  Future<void> _select(BuildContext context, T row) async {
    if (row.id == index.selected?.id) return;
    final ok = await onSelect(row.id);
    if (context.mounted && !ok) deskNotice(context, '列表已变化，请重新选择。');
  }

  Future<void> _picker(BuildContext context) async {
    final picked = await showModalBottomSheet<T>(
      context: context,
      useSafeArea: true,
      isScrollControlled: true,
      showDragHandle: true,
      builder: (sheet) => Padding(
        padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(sheet).bottom),
        child: FractionallySizedBox(
          heightFactor: .88,
          child: SafeArea(
            top: false,
            child: DeskCatalog(
              index: index,
              noun: noun,
              icon: icon,
              caption: caption,
              onSelect: (item) => Navigator.of(sheet).pop(item),
            ),
          ),
        ),
      ),
    );
    if (context.mounted && picked != null) await _select(context, picked);
  }

  @override
  Widget build(BuildContext context) {
    final selected = index.selected;
    if (selected == null) {
      return DeskNote(Icons.inbox_outlined, '暂无$noun', detail: '可在原工作台中创建。');
    }
    return LayoutBuilder(
      builder: (context, size) {
        final wide = size.maxWidth >= 740 || externalCatalog;
        final theme = Theme.of(context);
        return Row(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (wide && !externalCatalog) ...[
              SizedBox(
                width: 252,
                child: DeskCatalog(
                  index: index,
                  noun: noun,
                  icon: icon,
                  caption: caption,
                  onSelect: (item) => _select(context, item),
                ),
              ),
              const VerticalDivider(width: 1),
            ],
            Expanded(
              key: const ValueKey('desk-index-detail'),
              child: Column(
                children: [
                  if (size.maxHeight >= 109)
                    Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 6,
                        vertical: 4,
                      ),
                      child: Row(
                        children: [
                          if (!wide)
                            IconButton(
                              tooltip: '选择$noun',
                              icon: const Icon(
                                Icons.format_list_bulleted_rounded,
                              ),
                              onPressed: () => _picker(context),
                            )
                          else
                            Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 12,
                              ),
                              child: Icon(
                                icon(selected),
                                color: theme.colorScheme.primary,
                              ),
                            ),
                          Expanded(
                            child: InkWell(
                              onTap: wide ? null : () => _picker(context),
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  Text(
                                    selected.title,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: theme.textTheme.titleSmall?.copyWith(
                                      fontWeight: FontWeight.w600,
                                    ),
                                  ),
                                  Text(
                                    caption(selected),
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: theme.textTheme.labelSmall?.copyWith(
                                      color: theme.colorScheme.primary,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ),
                          ?trailing,
                        ],
                      ),
                    ),
                  const Divider(height: 1),
                  Expanded(child: detail),
                ],
              ),
            ),
          ],
        );
      },
    );
  }
}

class DeskCatalog<T extends DeskItem> extends StatefulWidget {
  const DeskCatalog({
    required this.index,
    required this.noun,
    required this.icon,
    required this.caption,
    required this.onSelect,
    super.key,
  });
  final DeskSelection<T> index;
  final String noun;
  final IconData Function(T) icon;
  final String Function(T) caption;
  final ValueChanged<T> onSelect;
  @override
  State<DeskCatalog<T>> createState() => _CatalogState<T>();
}

class _CatalogState<T extends DeskItem> extends State<DeskCatalog<T>> {
  String _filter = '';

  @override
  Widget build(BuildContext context) {
    final index = widget.index;
    final theme = Theme.of(context);
    final filtered = index.items
        .where((e) => e.title.toLowerCase().contains(_filter))
        .toList();
    final shown = index.items.length;
    final count = index.total;
    return CustomScrollView(
      primary: false,
      slivers: [
        SliverPadding(
          padding: const EdgeInsets.fromLTRB(12, 12, 12, 8),
          sliver: SliverToBoxAdapter(
            child: TextField(
              maxLength: 80,
              onChanged: (text) =>
                  setState(() => _filter = text.trim().toLowerCase()),
              decoration: InputDecoration(
                prefixIcon: const Icon(Icons.search),
                hintText: '筛选' + widget.noun,
                counterText: '',
                filled: true,
                fillColor: theme.colorScheme.surfaceContainer,
                border: OutlineInputBorder(
                  borderSide: BorderSide.none,
                  borderRadius: BorderRadius.circular(14),
                ),
              ),
            ),
          ),
        ),
        if (count > shown || filtered.isEmpty)
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.all(14),
              child: Text(
                filtered.isEmpty ? '当前列表中无匹配项' : '已显示 $shown / $count',
                style: theme.textTheme.labelMedium,
              ),
            ),
          ),
        SliverList.builder(
          itemCount: filtered.length,
          itemBuilder: (context, i) {
            final row = filtered[i];
            final selected = index.selected?.id == row.id;
            return Padding(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
              child: Material(
                color: selected
                    ? theme.colorScheme.primaryContainer
                    : Colors.transparent,
                borderRadius: BorderRadius.circular(14),
                clipBehavior: Clip.antiAlias,
                child: ListTile(
                  onTap: () => widget.onSelect(row),
                  selected: selected,
                  selectedColor: theme.colorScheme.onPrimaryContainer,
                  leading: Icon(widget.icon(row), size: 20),
                  title: Text(
                    row.title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                  subtitle: Text(
                    widget.caption(row),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
              ),
            );
          },
        ),
      ],
    );
  }
}

class NativeEntry extends StatelessWidget {
  const NativeEntry(this.label, this.onTap, {super.key});
  final String label;
  final VoidCallback? onTap;
  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Material(
      color: theme.colorScheme.surfaceContainerLow,
      child: InkWell(
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 48),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    label,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: theme.textTheme.labelMedium?.copyWith(
                      color: theme.colorScheme.onSurfaceVariant,
                    ),
                  ),
                ),
                if (onTap != null)
                  Icon(
                    Icons.open_in_new_rounded,
                    size: 18,
                    color: theme.colorScheme.primary,
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
