import 'package:flutter/material.dart';

import '../bridge/chat_bridge.dart';
import 'desk_parts.dart';

class KnowledgeDesk extends StatelessWidget {
  const KnowledgeDesk({required this.controller, super.key});
  final ChatController controller;
  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: controller,
    builder: (context, _) {
      final library = controller.library;
      if (library == null) return pendingDesk(controller, DeskPane.documents);
      if (library.items.isEmpty) {
        return const DeskNote(
          Icons.library_books_outlined,
          '暂无个人文档',
          detail: '请在原工作台的知识库中添加文本或导入文档。',
        );
      }
      return _SearchBooks(
        controller,
        library,
        key: ValueKey((controller, library.revision)),
      );
    },
  );
}

class _SearchBooks extends StatefulWidget {
  const _SearchBooks(this.controller, this.library, {super.key});
  final ChatController controller;
  final DocumentIndex library;
  @override
  State<_SearchBooks> createState() => _SearchBooksState();
}

class _SearchBooksState extends State<_SearchBooks> {
  final _text = TextEditingController();
  final _focus = FocusNode();
  final _scroll = ScrollController();
  LocalBook? _target;
  int _generation = 0;
  bool _busy = false;
  String? _error;
  List<Excerpt>? _results;

  @override
  void dispose() {
    _generation++;
    _scroll.dispose();
    _focus.dispose();
    _text.dispose();
    super.dispose();
  }

  void _invalidate() {
    _generation++;
    _results = null;
    _error = null;
    _busy = false;
  }

  void _scope(LocalBook? book) {
    setState(() {
      _invalidate();
      _target = book;
    });
    if (_scroll.hasClients) _scroll.jumpTo(0);
    _focus.requestFocus();
  }

  Future<void> _submit() async {
    if (_busy) return;
    final query = _text.text.trim();
    if (query.isEmpty) {
      _focus.requestFocus();
      return;
    }
    if (query.length > 4000 || query.contains('@kb:')) {
      setState(() {
        _invalidate();
        _error = query.length > 4000
            ? '请将检索内容缩短到 4000 字以内。'
            : '请直接点选文档，不用输入 @kb:。';
      });
      return;
    }
    _focus.unfocus();
    final request = ++_generation;
    setState(() {
      _busy = true;
      _error = null;
      _results = null;
    });
    final list = await widget.controller.searchLocal(
      query,
      documentId: _target?.id,
    );
    if (!mounted || request != _generation) return;
    setState(() {
      _busy = false;
      _results = list;
      if (list == null) _error = '本地检索未完成，请重新选择文档后重试。';
    });
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final library = widget.library;
    final items = library.items;
    final target = _target;
    final sources = _results;
    final error = _error;
    final total = library.total;
    return CustomScrollView(
      controller: _scroll,
      keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
      slivers: [
        SliverPadding(
          padding: const EdgeInsets.fromLTRB(14, 14, 14, 4),
          sliver: SliverToBoxAdapter(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text('个人知识库 · $total 份文档', style: theme.textTheme.titleMedium),
                const SizedBox(height: 4),
                Text(
                  '仅在本机查找原文，不调用模型。',
                  style: theme.textTheme.bodySmall?.copyWith(
                    color: theme.colorScheme.onSurfaceVariant,
                  ),
                ),
                if (target != null)
                  Row(
                    children: [
                      Icon(
                        Icons.article_outlined,
                        size: 18,
                        color: theme.colorScheme.primary,
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: Text(
                          '仅查找：' + target.title,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.textTheme.labelLarge,
                        ),
                      ),
                      IconButton(
                        tooltip: '取消文档限定',
                        icon: const Icon(Icons.close_rounded),
                        onPressed: () => _scope(null),
                      ),
                    ],
                  ),
                const SizedBox(height: 10),
                Row(
                  children: [
                    Expanded(
                      child: TextField(
                        key: const Key('kb-query'),
                        controller: _text,
                        focusNode: _focus,
                        textInputAction: TextInputAction.search,
                        maxLength: 4000,
                        onChanged: (_) => setState(_invalidate),
                        onSubmitted: (_) => _submit(),
                        decoration: InputDecoration(
                          labelText: '查找原文',
                          filled: true,
                          fillColor: theme.colorScheme.surfaceContainer,
                          counterText: '',
                          border: OutlineInputBorder(
                            borderRadius: BorderRadius.circular(14),
                            borderSide: BorderSide.none,
                          ),
                          suffixIcon: _text.text.isEmpty
                              ? null
                              : IconButton(
                                  tooltip: '清空检索',
                                  onPressed: () {
                                    _text.clear();
                                    setState(_invalidate);
                                  },
                                  icon: const Icon(Icons.clear_rounded),
                                ),
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    IconButton.filled(
                      tooltip: '本地检索',
                      onPressed: _busy || _text.text.trim().isEmpty
                          ? null
                          : _submit,
                      icon: const Icon(Icons.search_rounded),
                    ),
                  ],
                ),
                const SizedBox(height: 16),
                if (_busy)
                  const LinearProgressIndicator(semanticsLabel: '正在本地检索')
                else if (error != null)
                  Text(
                    error,
                    style: theme.textTheme.bodyMedium?.copyWith(
                      color: theme.colorScheme.error,
                    ),
                  )
                else if (sources != null)
                  Text(
                    sources.isEmpty ? '未找到相关片段，试试原文中的关键词。' : '相关片段 · 最多显示 5 条',
                    style: theme.textTheme.labelLarge,
                  )
                else
                  Text(
                    total > items.length
                        ? '点选可限定范围 · 显示前 160 份'
                        : '点选一份文档可限定检索范围',
                    style: theme.textTheme.labelMedium,
                  ),
              ],
            ),
          ),
        ),
        if (sources != null)
          SliverList.builder(
            itemCount: sources.length,
            itemBuilder: (_, i) => Padding(
              padding: const EdgeInsets.fromLTRB(14, 8, 14, 4),
              child: ExcerptCard(sources[i]),
            ),
          )
        else if (!_busy)
          SliverList.builder(
            itemCount: items.length,
            itemBuilder: (context, i) {
              final book = items[i];
              final selected = target?.id == book.id;
              return ListTile(
                key: ValueKey('book:' + book.id),
                selected: selected,
                leading: Icon(
                  selected
                      ? Icons.check_circle_rounded
                      : Icons.description_outlined,
                ),
                title: Text(
                  book.title,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                ),
                subtitle: Text(book.chunks.toString() + ' 个片段'),
                onTap: () => _scope(selected ? null : book),
              );
            },
          ),
      ],
    );
  }
}
