part of 'zhuque_dock.dart';

/// Only the layout is a tree. Pages remain siblings, never cloned or reparented.
sealed class _Node {
  const _Node();
  Iterable<DockStar> get leaves sync* {
    switch (this) {
      case _Page(:final star):
        yield star;
      case _Split(:final first, :final second):
        yield* first.leaves;
        yield* second.leaves;
    }
  }

  _Node? without(DockStar star) {
    if (this case _Page(star: final current))
      return current == star ? null : this;
    final split = this as _Split;
    final first = split.first.without(star);
    final second = split.second.without(star);
    if (first == null) return second;
    if (second == null) return first;
    return split.copy(first: first, second: second);
  }

  _Node mapPages(_Node Function(DockStar) fn) => switch (this) {
    _Page(:final star) => fn(star),
    final _Split pair => pair.copy(
      first: pair.first.mapPages(fn),
      second: pair.second.mapPages(fn),
    ),
  };

  _Node adjust(_Grip grip, double? delta) {
    if (this is _Page) return this;
    final p = this as _Split;
    if (p.id != grip.id) {
      return p.copy(
        first: p.first.adjust(grip, delta),
        second: p.second.adjust(grip, delta),
      );
    }
    // Include multiple sub-pixel pointer events received before a frame.
    final start = grip.clamp(p.ratio * grip.available);
    return p.copy(
      ratio: delta == null
          ? p.initial
          : grip.clamp(start + delta) / grip.available,
    );
  }
}

final class _Page extends _Node {
  const _Page(this.star);
  final DockStar star;
}

final class _Split extends _Node {
  const _Split(
    this.id,
    this.axis,
    this.first,
    this.second,
    this.initial,
    this.ratio,
  );
  final int id;
  final Axis axis;
  final _Node first;
  final _Node second;
  final double initial;
  final double ratio;
  _Split copy({_Node? first, _Node? second, double? ratio}) => _Split(
    id,
    axis,
    first ?? this.first,
    second ?? this.second,
    initial,
    ratio ?? this.ratio,
  );
}

class _Grip {
  const _Grip(
    this.id,
    this.axis,
    this.rect,
    this.available,
    this.min,
    this.max,
  );
  final int id;
  final Axis axis;
  final Rect rect;
  final double available, min, max;
  double clamp(double x) => x.clamp(min, max).toDouble();
}

/// One-pixel dividers; the invisible drag target overlaps the adjacent edges.
class _Frame {
  _Frame(this.stage, this.rtl);
  final DockStar stage;
  final bool rtl;
  final panes = <DockStar, Rect>{};
  final grips = <_Grip>[];

  static const _line = 1.0;
  static const _touch = 18.0;
  static const _row = 208.0;
  static const stageWidth = 360.0;
  static const sideWidth = 280.0;

  Size minimum(_Node node) {
    if (node case _Page(:final star))
      return Size(star == stage ? stageWidth : sideWidth, _row);
    final split = node as _Split;
    final a = minimum(split.first);
    final b = minimum(split.second);
    return split.axis == Axis.horizontal
        ? Size(a.width + b.width + _line, math.max(a.height, b.height))
        : Size(math.max(a.width, b.width), a.height + b.height + _line);
  }

  void layout(Size size, _Node root, DockStar selected) {
    var visible = root;
    while (visible is _Split) {
      final min = minimum(visible);
      if (min.width <= size.width && min.height <= size.height) break;
      // Compress only this render. Restore the user's exact tree after rotation.
      final others = visible.leaves.where((s) => s != selected);
      final victim =
          others.where((s) => s != stage).firstOrNull ?? others.first;
      visible = visible.without(victim)!;
    }
    _place(visible, Offset.zero & size);
  }

  void _place(_Node node, Rect box) {
    if (node case _Page(:final star)) {
      panes[star] = box;
      return;
    }
    final p = node as _Split;
    final x = p.axis == Axis.horizontal;
    double extent(Size size) => x ? size.width : size.height;
    final total = extent(box.size) - _line;
    final min = extent(minimum(p.first));
    final max = math.max(min, total - extent(minimum(p.second)));
    final before = (total * p.ratio).clamp(min, max).toDouble();
    final after = total - before;
    final edge = x ? box.left + (rtl ? after : before) : box.top + before;
    final center = x
        ? Offset(edge + .5, box.center.dy)
        : Offset(box.center.dx, edge + .5);
    final hit = Rect.fromCenter(
      center: center,
      width: x ? _touch : box.width,
      height: x ? box.height : _touch,
    );
    grips.add(_Grip(p.id, p.axis, hit, total, min, max));
    final left = Rect.fromLTRB(
      box.left,
      box.top,
      x ? edge : box.right,
      x ? box.bottom : edge,
    );
    final right = Rect.fromLTRB(
      x ? edge + _line : box.left,
      x ? box.top : edge + _line,
      box.right,
      box.bottom,
    );
    _place(p.first, x && rtl ? right : left);
    _place(p.second, x && rtl ? left : right);
  }
}
