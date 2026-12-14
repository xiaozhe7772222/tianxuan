part of 'zhuque_dock.dart';

/// The seven station markers form a continuous line along the active rail.
/// No status (success, health or connectivity) is encoded by this ornament.
class _StarJoint extends CustomPainter {
  const _StarJoint(
    this.index,
    this.bottom,
    this.direction,
    this.selected,
    this.color,
  );

  final int index;
  final bool bottom;
  final TextDirection direction;
  final bool selected;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final rtl = direction == TextDirection.rtl;
    const inset = 5.0;
    final center = bottom
        ? Offset(size.width / 2, inset)
        : Offset(rtl ? size.width - inset : inset, size.height / 2);
    final delta = bottom
        ? Offset((rtl ? -1 : 1) * size.width / 2, 0)
        : Offset(0, size.height / 2 + 4);
    final link = Paint()
      ..color = color.withValues(alpha: .25)
      ..strokeWidth = .8;
    if (index > 0) canvas.drawLine(center - delta, center, link);
    if (index < _seven.length - 1)
      canvas.drawLine(center, center + delta, link);
    if (!selected) {
      canvas.drawCircle(
        center,
        1.7,
        Paint()..color = color.withValues(alpha: .52),
      );
      return;
    }
    canvas.save();
    canvas.translate(center.dx, center.dy);
    canvas.rotate(math.pi / 4);
    canvas.drawRect(
      Rect.fromCenter(center: Offset.zero, width: 5.4, height: 5.4),
      Paint()..color = color,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(_StarJoint oldDelegate) =>
      oldDelegate.index != index ||
      oldDelegate.bottom != bottom ||
      oldDelegate.direction != direction ||
      oldDelegate.selected != selected ||
      oldDelegate.color != color;
}
