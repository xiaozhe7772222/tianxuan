import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'git_diff.dart';
import 'project_read.dart';

enum TxGitKind {
  added('新增', 'A'),
  modified('修改', 'M'),
  deleted('删除', 'D'),
  untracked('未跟踪', '?'),
  conflict('冲突', '!');

  const TxGitKind(this.label, this.mark);
  final String label;
  final String mark;
}

class TxGitChange {
  const TxGitChange(this.path, this.kind, {required this.staged});
  final String path;
  final TxGitKind kind;
  final bool staged;
}

class TxGitSnapshot implements ProjectSnapshot {
  TxGitSnapshot({
    required this.projectId,
    required List<TxGitChange> changes,
    required this.totalCount,
    required this.stagedPreview,
  }) : changes = List.unmodifiable(changes);

  @override
  final String projectId;
  final List<TxGitChange> changes;
  final int totalCount;
  final String stagedPreview;
}

abstract interface class TxGitSource implements ProjectSource<TxGitSnapshot> {}

class ChannelGitSource implements TxGitSource {
  const ChannelGitSource();
  static const channel = MethodChannel('top.wkbin.tianxuan.front/git');

  @override
  Future<TxGitSnapshot> read(String projectId) async {
    final map = await readProject(channel, 'readChanges', projectId);
    final total = map['totalCount'],
        rows = map['changes'],
        preview = map['stagedPreview'];
    if (rows is! List<Object?> ||
        rows.length > 400 ||
        total is! int ||
        total < rows.length ||
        preview is! String ||
        preview.length > 8000) {
      throw const FormatException();
    }
    var budget = 65536;
    final changes = <TxGitChange>[];
    for (final row in rows) {
      if (row is! Map<Object?, Object?>) throw const FormatException();
      final path = row['path'], staged = row['staged'];
      if (path is! String ||
          path.isEmpty ||
          path.length > budget ||
          path.startsWith('/') ||
          path.split('/').contains('..') ||
          staged is! bool) {
        throw const FormatException();
      }
      budget -= path.length;
      final kind = switch (row['changeType']) {
        'ADDED' => TxGitKind.added,
        'MODIFIED' => TxGitKind.modified,
        'DELETED' => TxGitKind.deleted,
        'UNTRACKED' => TxGitKind.untracked,
        'CONFLICT' => TxGitKind.conflict,
        _ => throw const FormatException(),
      };
      changes.add(TxGitChange(path, kind, staged: staged));
    }
    return TxGitSnapshot(
      projectId: projectId,
      changes: changes,
      totalCount: total,
      stagedPreview: preview,
    );
  }
}

class TxGitPane extends StatelessWidget {
  const TxGitPane({
    super.key,
    required this.projectId,
    this.projectName,
    this.source = const ChannelGitSource(),
  });

  final String? projectId;
  final String? projectName;
  final TxGitSource source;

  @override
  Widget build(BuildContext context) => ProjectReadFrame<TxGitSnapshot>(
    projectId: projectId,
    projectName: projectName,
    source: source,
    title: 'Git · 只读',
    icon: Icons.account_tree_outlined,
    builder: (context, data) => _Changes(data),
  );
}

class _Changes extends StatefulWidget {
  const _Changes(this.data);
  final TxGitSnapshot data;

  @override
  State<_Changes> createState() => _ChangesState();
}

class _ChangesState extends State<_Changes> {
  bool _preview = false;
  late final _lines = parseGitPreview(widget.data.stagedPreview);
  late final _paired = splitGitPreview(_lines);

  @override
  Widget build(BuildContext context) {
    final data = widget.data;
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    if (data.totalCount == 0) {
      return Center(child: Text('工作区没有改动', style: theme.textTheme.bodyMedium));
    }
    Widget tab(String label, bool preview) {
      final selected = _preview == preview;
      return Semantics(
        selected: selected,
        child: TextButton(
          style: TextButton.styleFrom(
            foregroundColor: selected
                ? colors.onPrimaryContainer
                : colors.onSurfaceVariant,
            backgroundColor: selected ? colors.primaryContainer : null,
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(10),
            ),
          ),
          onPressed: () => setState(() => _preview = preview),
          child: Text(label),
        ),
      );
    }

    return LayoutBuilder(
      builder: (context, constraints) {
        final split =
            constraints.maxWidth >=
            660 * MediaQuery.textScalerOf(context).scale(13) / 13;
        final changes = data.changes;
        final hasConflicts = changes.any((c) => c.kind == TxGitKind.conflict);
        final hasIndex = changes.any((c) => c.staged);
        return CustomScrollView(
          primary: false,
          key: ValueKey(_preview),
          slivers: [
            SliverToBoxAdapter(
              child: SingleChildScrollView(
                primary: false,
                scrollDirection: Axis.horizontal,
                padding: const EdgeInsets.symmetric(horizontal: 8),
                child: Row(
                  children: [
                    tab('变更 ${data.totalCount}', false),
                    const SizedBox(width: 4),
                    tab('暂存预览', true),
                  ],
                ),
              ),
            ),
            if (!_preview) ...[
              if (data.totalCount > changes.length)
                _TextStrip('仅显示前 ${changes.length} 个路径，共 ${data.totalCount} 个'),
              SliverList.builder(
                itemCount: changes.length,
                itemBuilder: (_, index) => _ChangeTile(changes[index]),
              ),
            ] else if (_lines.isEmpty) ...[
              _TextStrip(
                hasConflicts
                    ? '存在冲突，暂不显示差异'
                    : hasIndex || data.totalCount > changes.length
                    ? '暂存差异暂不可预览'
                    : '没有暂存内容，预览不显示未暂存改动',
              ),
            ] else ...[
              _TextStrip('HEAD → 暂存区 · ${split ? "并排对照" : "统一差异"} · 仅为节选'),
              if (split)
                SliverToBoxAdapter(
                  child: Directionality(
                    textDirection: TextDirection.ltr,
                    child: Row(
                      children: const [
                        Expanded(child: Center(child: Text('修改前'))),
                        Expanded(child: Center(child: Text('暂存后'))),
                      ],
                    ),
                  ),
                ),
              SliverList.builder(
                itemCount: split ? _paired.length : _lines.length,
                itemBuilder: (_, index) {
                  if (!split) return _Code(_lines[index]);
                  final pair = _paired[index];
                  if (pair.header != null) return _Code(pair.header!);
                  return Row(
                    textDirection: TextDirection.ltr,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Expanded(
                        child: pair.before != null
                            ? _Code(pair.before!, old: true)
                            : const SizedBox.shrink(),
                      ),
                      Expanded(
                        child: pair.after != null
                            ? _Code(pair.after!)
                            : const SizedBox.shrink(),
                      ),
                    ],
                  );
                },
              ),
            ],
            const SliverToBoxAdapter(child: SizedBox(height: 16)),
          ],
        );
      },
    );
  }
}

class _TextStrip extends StatelessWidget {
  const _TextStrip(this.text);
  final String text;
  @override
  Widget build(BuildContext context) => SliverToBoxAdapter(
    child: Padding(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      child: Text(text, style: Theme.of(context).textTheme.bodySmall),
    ),
  );
}

class _ChangeTile extends StatelessWidget {
  const _ChangeTile(this.change);
  final TxGitChange change;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final kind = change.kind;
    final tone = switch (kind) {
      TxGitKind.conflict || TxGitKind.deleted => colors.error,
      TxGitKind.added => colors.tertiary,
      TxGitKind.untracked => colors.onSurfaceVariant,
      TxGitKind.modified => colors.primary,
    };
    final status = kind == TxGitKind.conflict
        ? kind.label
        : change.staged
        ? '${kind.label} · 含暂存改动'
        : kind == TxGitKind.untracked
        ? kind.label
        : '${kind.label} · 未暂存';
    return DecoratedBox(
      decoration: BoxDecoration(
        border: Border(
          bottom: BorderSide(color: colors.outlineVariant, width: 0.5),
        ),
      ),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 11),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            ExcludeSemantics(
              child: Text(
                kind.mark,
                style: TextStyle(
                  color: tone,
                  fontFamily: 'monospace',
                  fontWeight: FontWeight.bold,
                ),
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    visibleText(change.path),
                    textDirection: TextDirection.ltr,
                    style: theme.textTheme.bodyMedium?.copyWith(
                      fontFamily: 'monospace',
                    ),
                  ),
                  const SizedBox(height: 3),
                  Text(
                    status,
                    style: theme.textTheme.labelMedium?.copyWith(color: tone),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _Code extends StatelessWidget {
  const _Code(this.line, {this.old = false});
  final GitLine line;
  final bool old;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final number = old ? line.before : line.after ?? line.before;
    final (prefix, tint) = switch (line.kind) {
      GitLineKind.addition => (
        '+',
        theme.brightness == Brightness.dark
            ? const Color(0xff7cd9b0)
            : const Color(0xff166344),
      ),
      GitLineKind.removal => ('−', colors.error),
      GitLineKind.context => (' ', colors.onSurface),
      GitLineKind.header => ('', colors.onSurfaceVariant),
    };
    final body = TextStyle(
      fontFamily: 'monospace',
      height: 1.45,
      fontSize: 13,
      color: tint,
    );
    final marked =
        line.kind == GitLineKind.addition || line.kind == GitLineKind.removal;
    return Container(
      color: marked
          ? tint.withValues(alpha: 0.09)
          : number == null
          ? colors.surfaceContainerHigh
          : null,
      padding: EdgeInsets.symmetric(
        horizontal: 10,
        vertical: number == null ? 4 : 1,
      ),
      child: Text.rich(
        TextSpan(
          children: [
            if (number != null)
              TextSpan(
                text: '${number.toString().padLeft(3)} ',
                style: body.copyWith(
                  color: colors.onSurfaceVariant,
                  fontSize: 11,
                ),
              ),
            if (prefix.isNotEmpty)
              TextSpan(
                text: '$prefix ',
                style: body.copyWith(fontWeight: FontWeight.bold),
              ),
            TextSpan(text: visibleText(line.text)),
          ],
        ),
        style: body,
        textDirection: TextDirection.ltr,
      ),
    );
  }
}
