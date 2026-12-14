import 'dart:math' as math;

import 'package:flutter/material.dart';

/// Inherit system CJK fallbacks and the host typography. Vermilion is an
/// accent, not a default health/error indicator.
ThemeData zhuqueTheme(Brightness brightness, {ThemeData? base}) {
  final dark = brightness == Brightness.dark;
  final colors =
      ColorScheme.fromSeed(
        seedColor: const Color(0xffa94731),
        brightness: brightness,
      ).copyWith(
        primary: dark ? const Color(0xffffb5a0) : const Color(0xff944a32),
        onPrimary: dark ? const Color(0xff5a1c08) : Colors.white,
        primaryContainer: dark
            ? const Color(0xff52241e)
            : const Color(0xffffdbd1),
        onPrimaryContainer: dark
            ? const Color(0xffffdbd1)
            : const Color(0xff3b0900),
        secondary: dark ? const Color(0xffb8c9ee) : const Color(0xff435d87),
        onSecondary: dark ? const Color(0xff132b4c) : Colors.white,
        secondaryContainer: dark
            ? const Color(0xff223454)
            : const Color(0xffdae7ff),
        onSecondaryContainer: dark
            ? const Color(0xffdae7ff)
            : const Color(0xff122746),
        tertiary: dark ? const Color(0xffffcd86) : const Color(0xff78541c),
        surface: dark ? const Color(0xff121318) : const Color(0xfffaf8fd),
        onSurface: dark ? const Color(0xffe9e3e6) : const Color(0xff1a1b21),
        onSurfaceVariant: dark
            ? const Color(0xffcac2ca)
            : const Color(0xff45464f),
        surfaceContainerLowest: dark ? const Color(0xff0d0e13) : Colors.white,
        surfaceContainerLow: dark
            ? const Color(0xff19191f)
            : const Color(0xfff5f2f6),
        surfaceContainer: dark
            ? const Color(0xff201f26)
            : const Color(0xffeeebf2),
        surfaceContainerHigh: dark
            ? const Color(0xff2a2932)
            : const Color(0xffe8e5ec),
        surfaceContainerHighest: dark
            ? const Color(0xff36343d)
            : const Color(0xffe2dfe7),
        outlineVariant: dark
            ? const Color(0xff49434d)
            : const Color(0xffc9c3cd),
      );
  final themed = ThemeData.from(colorScheme: colors, useMaterial3: true);
  return (base ?? themed).copyWith(
    colorScheme: colors,
    textTheme: base?.brightness == brightness
        ? base!.textTheme
        : themed.textTheme,
    scaffoldBackgroundColor: colors.surface,
    dividerColor: colors.outlineVariant,
  );
}

/// Original scalable Zhuque crest. No bitmaps or perpetual animation.
class ZhuqueMark extends StatelessWidget {
  const ZhuqueMark({super.key, this.size = 40});
  final double size;
  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: RepaintBoundary(
      child: CustomPaint(
        size: Size.square(size),
        painter: _Feathers(Theme.of(context).brightness == Brightness.dark),
      ),
    ),
  );
}

class _Feathers extends CustomPainter {
  const _Feathers(this.dark);
  final bool dark;

  @override
  void paint(Canvas canvas, Size size) {
    final edge = math.min(size.width, size.height);
    canvas.translate((size.width - edge) / 2, (size.height - edge) / 2);
    canvas.scale(edge / 100);
    final gold = dark ? const Color(0xffffd596) : const Color(0xffb96b17);
    final plumage = Paint()
      ..shader = LinearGradient(
        begin: Alignment.topCenter,
        end: Alignment.bottomCenter,
        colors: [
          dark ? const Color(0xffffb283) : const Color(0xffc34324),
          dark ? const Color(0xffff7254) : const Color(0xff8a291a),
        ],
      ).createShader(const Rect.fromLTWH(0, 12, 100, 72));
    final wing = Path()
      ..moveTo(2, 14)
      ..cubicTo(11, 23, 34, 23, 44, 40)
      ..lineTo(47, 56)
      ..cubicTo(38, 37, 8, 39, 2, 14)
      ..moveTo(9, 36)
      ..cubicTo(25, 45, 35, 44, 43, 59)
      ..cubicTo(24, 55, 17, 52, 9, 36)
      ..moveTo(22, 59)
      ..quadraticBezierTo(35, 60, 45, 64)
      ..quadraticBezierTo(40, 77, 29, 82)
      ..quadraticBezierTo(39, 69, 22, 59);
    canvas.drawPath(wing, plumage);
    canvas.save();
    canvas.translate(100, 0);
    canvas.scale(-1, 1);
    canvas.drawPath(wing, plumage);
    canvas.restore();
    final flame = Path()
      ..moveTo(52, 5)
      ..cubicTo(52, 16, 34, 16, 48, 34)
      ..quadraticBezierTo(51, 39, 50, 52)
      ..cubicTo(55, 44, 54, 28, 66, 28)
      ..quadraticBezierTo(60, 21, 52, 24)
      ..quadraticBezierTo(48, 21, 52, 5)
      ..moveTo(50, 56)
      ..cubicTo(51, 69, 65, 79, 50, 97)
      ..cubicTo(35, 79, 49, 69, 50, 56);
    canvas.drawPath(flame, Paint()..color = gold);
  }

  @override
  bool shouldRepaint(_Feathers oldDelegate) => dark != oldDelegate.dark;
}

/// Pre-dawn gradient is static and behind chrome, never behind text editors.
class ZhuqueSky extends StatelessWidget {
  const ZhuqueSky({super.key});
  @override
  Widget build(BuildContext context) {
    final dark = Theme.of(context).brightness == Brightness.dark;
    return RepaintBoundary(
      child: DecoratedBox(
        decoration: BoxDecoration(
          gradient: LinearGradient(
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
            colors: dark
                ? const [
                    Color(0xff25151b),
                    Color(0xff100f15),
                    Color(0xff111d33),
                  ]
                : const [
                    Color(0xffffe9df),
                    Color(0xfff7f4f7),
                    Color(0xffe6efff),
                  ],
            stops: const [0, .46, 1],
          ),
        ),
      ),
    );
  }
}
