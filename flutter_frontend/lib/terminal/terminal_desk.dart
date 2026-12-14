import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'project_read.dart';

class TxTerminalSnapshot implements ProjectSnapshot {
  TxTerminalSnapshot({
    required this.projectId,
    required this.columns,
    required List<String> lines,
    Set<int> hidden = const {},
  }) : lines = List.unmodifiable(lines),
       hidden = Set.unmodifiable(hidden);

  @override
  final String projectId;
  final int columns;
  final List<String> lines;
  final Set<int> hidden;
}

abstract interface class TxTerminalSource
    implements ProjectSource<TxTerminalSnapshot> {}

class ChannelTerminalSource implements TxTerminalSource {
  const ChannelTerminalSource();
  static const channel = MethodChannel('top.wkbin.tianxuan.front/terminal');

  @override
  Future<TxTerminalSnapshot> read(String projectId) async {
    final map = await readProject(channel, 'readScreen', projectId);
    final columns = map['columns'],
        rawLines = map['lines'],
        rawHidden = map['hidden'];
    if (columns is! int ||
        columns < 1 ||
        columns > 400 ||
        rawLines is! List<Object?> ||
        rawLines.isEmpty ||
        rawLines.length > 200 ||
        rawHidden is! List<Object?> ||
        rawHidden.length > rawLines.length) {
      throw const FormatException();
    }
    final hidden = <int>{};
    for (final row in rawHidden) {
      if (row is! int ||
          row < 0 ||
          row >= rawLines.length ||
          !hidden.add(row)) {
        throw const FormatException();
      }
    }
    var budget = 96000;
    final lines = <String>[];
    for (final line in rawLines) {
      if (line is! String ||
          line.length > budget ||
          (hidden.contains(lines.length) && line.isNotEmpty)) {
        throw const FormatException();
      }
      budget -= line.length;
      lines.add(line);
    }
    return TxTerminalSnapshot(
      projectId: projectId,
      columns: columns,
      lines: lines,
      hidden: hidden,
    );
  }
}

/// No user input or resize is ever sent from this display to a PTY.
class TerminalDesk extends StatelessWidget {
  const TerminalDesk({
    super.key,
    required this.projectId,
    this.projectName,
    this.source = const ChannelTerminalSource(),
  });

  final String? projectId;
  final String? projectName;
  final TxTerminalSource source;

  @override
  Widget build(BuildContext context) => ProjectReadFrame<TxTerminalSnapshot>(
    projectId: projectId,
    projectName: projectName,
    source: source,
    title: '终端快照',
    icon: Icons.terminal_rounded,
    prompt: '只读查看从此项目启动的本机会话。当前屏可能包含切换目录后的输出，不会读取历史记录。',
    builder: (context, data) => _Screen(data),
  );
}

class _Screen extends StatefulWidget {
  const _Screen(this.data);
  final TxTerminalSnapshot data;
  @override
  State<_Screen> createState() => _ScreenState();
}

class _ScreenState extends State<_Screen> {
  final _horizontal = ScrollController();
  final _vertical = ScrollController();
  double _size = 13;

  @override
  void dispose() {
    _horizontal.dispose();
    _vertical.dispose();
    super.dispose();
  }

  void _move(ScrollController controller, double direction) {
    if (!controller.hasClients) return;
    final p = controller.position;
    final target = (p.pixels + direction * p.viewportDimension * 0.8)
        .clamp(p.minScrollExtent, p.maxScrollExtent)
        .toDouble();
    controller.animateTo(
      target,
      duration: const Duration(milliseconds: 180),
      curve: Curves.easeOut,
    );
  }

  @override
  Widget build(BuildContext context) {
    final data = widget.data;
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    return Directionality(
      textDirection: TextDirection.ltr,
      child: LayoutBuilder(
        builder: (context, box) {
          final screen = DecoratedBox(
            decoration: BoxDecoration(
              color: colors.surfaceContainerLow,
              border: Border.symmetric(
                horizontal: BorderSide(color: colors.outlineVariant),
              ),
            ),
            child: Scrollbar(
              controller: _vertical,
              child: SingleChildScrollView(
                controller: _vertical,
                child: SingleChildScrollView(
                  controller: _horizontal,
                  scrollDirection: Axis.horizontal,
                  padding: const EdgeInsets.all(12),
                  child: ConstrainedBox(
                    constraints: BoxConstraints(
                      minWidth: math.max(0, box.maxWidth - 24),
                    ),
                    child: Text.rich(
                      TextSpan(
                        children: [
                          for (var i = 0; i < data.lines.length; i++) ...[
                            if (i > 0) const TextSpan(text: '\n'),
                            if (data.hidden.contains(i))
                              TextSpan(
                                text: '〔内容已隐藏〕',
                                style: TextStyle(
                                  color: colors.onSurfaceVariant,
                                ),
                              )
                            else
                              TextSpan(text: visibleText(data.lines[i])),
                          ],
                        ],
                      ),
                      style: TextStyle(
                        fontFamily: 'monospace',
                        fontSize: _size,
                        height: 1.35,
                        color: colors.onSurface,
                      ),
                      textDirection: TextDirection.ltr,
                      softWrap: false,
                    ),
                  ),
                ),
              ),
            ),
          );
          if (box.maxHeight < 100) return screen;
          return Column(
            children: [
              Expanded(child: screen),
              SingleChildScrollView(
                primary: false,
                scrollDirection: Axis.horizontal,
                padding: const EdgeInsets.symmetric(horizontal: 8),
                child: Row(
                  children: [
                    Text(
                      '只读 ${data.columns}×${data.lines.length}',
                      style: theme.textTheme.labelMedium,
                    ),
                    const SizedBox(width: 8),
                    IconButton(
                      tooltip: '减小快照文字',
                      icon: const Icon(Icons.text_decrease_rounded, size: 18),
                      onPressed: _size > 11
                          ? () => setState(() => _size -= 1)
                          : null,
                    ),
                    IconButton(
                      tooltip: '放大快照文字',
                      icon: const Icon(Icons.text_increase_rounded, size: 18),
                      onPressed: _size < 24
                          ? () => setState(() => _size += 1)
                          : null,
                    ),
                    IconButton(
                      tooltip: '快照向左滚动',
                      icon: const Icon(Icons.arrow_back_rounded, size: 18),
                      onPressed: () => _move(_horizontal, -1),
                    ),
                    IconButton(
                      tooltip: '快照向右滚动',
                      icon: const Icon(Icons.arrow_forward_rounded, size: 18),
                      onPressed: () => _move(_horizontal, 1),
                    ),
                    IconButton(
                      tooltip: '快照向上滚动',
                      icon: const Icon(Icons.arrow_upward_rounded, size: 18),
                      onPressed: () => _move(_vertical, -1),
                    ),
                    IconButton(
                      tooltip: '快照向下滚动',
                      icon: const Icon(Icons.arrow_downward_rounded, size: 18),
                      onPressed: () => _move(_vertical, 1),
                    ),
                  ],
                ),
              ),
            ],
          );
        },
      ),
    );
  }
}
