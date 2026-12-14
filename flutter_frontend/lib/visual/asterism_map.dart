import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

/// A reading is an observation, not a passing health check.
enum AsterismStatus { observed, ready, attention, failed }

@immutable
class AsterismReading {
  const AsterismReading(this.value, {this.status = AsterismStatus.observed});
  final String value;
  final AsterismStatus status;
}

const _mansions = '角亢氐房心尾箕斗牛女虚危室壁奎娄胃昴毕觜参井鬼柳星张翼轸';
const _groups = ['东方青龙', '北方玄武', '西方白虎', '南方朱雀'];

/// Schematic diagnostic wheel, not astronomical positions. Indices are fixed
/// (1..28). Missing, blank or out-of-range data never counts as connected.
class AsterismMap extends StatelessWidget {
  const AsterismMap({super.key, this.readings = const {}, this.bottom});
  final Map<int, AsterismReading> readings;
  final Widget? bottom;

  static const labels = <String>[
    '工作区',
    '文件列表',
    '文本预览',
    'Git',
    '暂存差异',
    '终端',
    '构建',
    '对话',
    '模型',
    '工具',
    '审批',
    '工作流',
    '知识库',
    '任务',
    '浏览器视图',
    'CDP',
    '网络',
    '会话同步',
    '后台任务',
    '通知',
    '悬浮窗',
    '环境阶段',
    '模式偏好',
    '发行版',
    '省电豁免',
    '可用内存',
    '存储',
    '日志',
  ];

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final values = List<AsterismReading?>.generate(labels.length, (index) {
      final reading = readings[index + 1];
      return reading == null || reading.value.trim().isEmpty ? null : reading;
    });
    final count = values.whereType<AsterismReading>().length;
    return SingleChildScrollView(
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text('二十八宿 · 诊断', style: theme.textTheme.titleLarge),
          const SizedBox(height: 4),
          Text(
            '已获读数 $count / 28，未接 ${28 - count} 项',
            key: const ValueKey('asterism-count'),
            style: theme.textTheme.bodyMedium?.copyWith(
              color: theme.colorScheme.onSurfaceVariant,
            ),
          ),
          const SizedBox(height: 12),
          Align(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 350),
              child: AspectRatio(
                aspectRatio: 1,
                child: ExcludeSemantics(
                  // Readings also appear in text below, at system scale.
                  child: RepaintBoundary(
                    child: CustomPaint(
                      painter: _Orbit(theme.colorScheme, [
                        for (final item in values) item?.status,
                      ]),
                      child: Center(
                        child: FractionallySizedBox(
                          widthFactor: .36,
                          child: FittedBox(
                            fit: BoxFit.scaleDown,
                            child: Text(
                              '$count / 28',
                              style: theme.textTheme.headlineSmall,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
          const SizedBox(height: 12),
          Text(
            '实心表示有读数，空心表示未接。读数不代表检测通过。',
            style: theme.textTheme.bodySmall?.copyWith(
              color: theme.colorScheme.onSurfaceVariant,
            ),
          ),
          if (bottom != null) ...[const SizedBox(height: 16), bottom!],
          for (int group = 0; group < 4; group++)
            _Sector(group: group, values: values),
        ],
      ),
    );
  }
}

class _Sector extends StatelessWidget {
  const _Sector({required this.group, required this.values});
  final int group;
  final List<AsterismReading?> values;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final start = group * 7;
    final count = values
        .skip(start)
        .take(7)
        .whereType<AsterismReading>()
        .length;
    return ExpansionTile(
      key: PageStorageKey('asterism-sector-$group'),
      tilePadding: EdgeInsets.zero,
      title: Text('${_groups[group]} · $count / 7'),
      initiallyExpanded: count != 0,
      children: [
        for (var index = start; index < start + 7; index++)
          Padding(
            key: ValueKey('asterism-${index + 1}'),
            padding: const EdgeInsets.symmetric(vertical: 8),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Padding(
                  padding: const EdgeInsetsDirectional.only(top: 3, end: 10),
                  child: Icon(
                    switch (values[index]?.status) {
                      null => Icons.circle_outlined,
                      AsterismStatus.observed => Icons.circle,
                      AsterismStatus.ready => Icons.check_circle_rounded,
                      AsterismStatus.attention => Icons.warning_rounded,
                      AsterismStatus.failed => Icons.error_rounded,
                    },
                    semanticLabel: switch (values[index]?.status) {
                      null => null,
                      AsterismStatus.observed => '有读数',
                      AsterismStatus.ready => '就绪',
                      AsterismStatus.attention => '注意',
                      AsterismStatus.failed => '失败',
                    },
                    size: 16,
                    color: _color(theme.colorScheme, values[index]?.status),
                  ),
                ),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        '${_mansions[index]}宿 · ${AsterismMap.labels[index]}',
                        style: theme.textTheme.titleSmall,
                      ),
                      Text(
                        values[index]?.value ?? '未接',
                        style: theme.textTheme.bodyMedium?.copyWith(
                          color: theme.colorScheme.onSurfaceVariant,
                        ),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
      ],
    );
  }
}

Color _color(ColorScheme colors, AsterismStatus? status) => switch (status) {
  null => colors.outline,
  AsterismStatus.observed => colors.secondary,
  AsterismStatus.ready => colors.primary,
  AsterismStatus.attention => colors.tertiary,
  AsterismStatus.failed => colors.error,
};

class _Orbit extends CustomPainter {
  const _Orbit(this.colors, this.statuses);
  final ColorScheme colors;
  final List<AsterismStatus?> statuses;

  @override
  void paint(Canvas canvas, Size size) {
    final center = size.center(Offset.zero);
    final radius = math.min(size.width, size.height) / 2;
    final paint = Paint()
      ..color = colors.outlineVariant
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1;
    canvas.drawCircle(center, radius * .48, paint);
    canvas.drawCircle(center, radius * .68, paint);
    final fontSize = (radius / 10).clamp(9.0, 14.0);
    for (int group = 0; group < 4; group++) {
      final start = (group - 1) * math.pi / 2;
      canvas.drawArc(
        Rect.fromCircle(center: center, radius: radius * .99),
        start + .03,
        math.pi / 2 - .06,
        false,
        paint,
      );
      for (int i = 0; i < 7; i++) {
        final index = group * 7 + i;
        final theta = start + math.pi * (i + .5) / 14;
        final status = statuses[index];
        final color = _color(colors, status);
        final direction = Offset.fromDirection(theta);
        final point = center + direction * (radius * .68);
        canvas.drawCircle(point, 4.5, Paint()..color = colors.surface);
        canvas.drawCircle(
          point,
          3.6,
          Paint()
            ..color = color
            ..strokeWidth = 1.5
            ..style = status == null
                ? PaintingStyle.stroke
                : PaintingStyle.fill,
        );
        final label = TextPainter(
          text: TextSpan(
            text: _mansions[index],
            style: TextStyle(
              fontSize: fontSize,
              color: status == null ? colors.onSurfaceVariant : color,
            ),
          ),
          textDirection: TextDirection.ltr,
        )..layout();
        label.paint(
          canvas,
          center +
              direction * (radius * .85) -
              Offset(label.width / 2, label.height / 2),
        );
        label.dispose();
      }
    }
  }

  @override
  bool shouldRepaint(_Orbit oldDelegate) =>
      colors != oldDelegate.colors ||
      !listEquals(statuses, oldDelegate.statuses);
}
