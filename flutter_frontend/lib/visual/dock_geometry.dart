part of 'zhuque_dock.dart';

typedef _Track = (int columns, int primary);
typedef _Handle = ({Axis axis, int index, Rect rect});

/// Store shares of surplus room, not rounded physical pixels. A drag can
/// reverse immediately at an edge. Growing the window restores preferences.
class _DockGeometry {
  static const _gap = 16.0;
  static const _primary = 360.0;
  static const _secondary = 280.0;
  static const _row = 288.0;

  final _columns = <_Track, List<double>>{};
  final _rows = <(_Track, int), double>{};

  List<double> _defaults(_Track track) => switch (track) {
    (1, _) => [1],
    (2, 0) => [.69, .31],
    (2, 1) => [.23, .77],
    (3, _) => [.10, .64, .26],
    _ => [.12, .52, .18, .18],
  };

  void adjust(_Frame frame, _Handle handle, double delta) {
    final index = handle.index;
    if (handle.axis == Axis.vertical) {
      if (frame.rowSurplus <= 0) return;
      final key = (frame.track, index);
      _rows[key] = ((_rows[key] ?? .5) + delta / frame.rowSurplus).clamp(
        0.0,
        1.0,
      );
    } else {
      if (frame.colSurplus <= 0) return;
      final shares = _columns[frame.track] ??= _defaults(frame.track);
      final shift = (delta / frame.colSurplus).clamp(
        -shares[index],
        shares[index + 1],
      );
      shares[index] += shift;
      shares[index + 1] -= shift;
    }
  }

  void reset(_Frame frame, _Handle handle) {
    if (handle.axis == Axis.vertical) {
      _rows.remove((frame.track, handle.index));
    } else {
      _columns.remove(frame.track);
    }
  }

  _Frame layout({
    required Size size,
    required bool rtl,
    required DockStar main,
    required List<DockStar> candidates,
  }) {
    final fit = (1 + ((size.width - _primary) / (_secondary + _gap)).floor())
        .clamp(1, 4);
    final rows = size.height >= 2 * _row + _gap ? 2 : 1;
    final shown = candidates.take(fit * rows).toList();
    if (shown.length < 2) {
      final single = _Frame((1, 0), 0, 0);
      if (shown.isNotEmpty) single.panes[shown.first] = Offset.zero & size;
      return single;
    }

    // Keep a tall editor/message history when three columns already suffice.
    final count = math.min(
      fit,
      rows == 2 && shown.length <= 5 ? math.min(3, shown.length) : shown.length,
    );
    final primary = shown.contains(main) ? main : shown.first;
    final others = shown.where((star) => star != primary).toList()
      ..sort((a, b) => a.index.compareTo(b.index));
    final middle =
        count > 2 || (count == 2 && others.first == DockStar.workspace) ? 1 : 0;
    final lanes = List.generate(count, (_) => <DockStar>[]);
    lanes[middle].add(primary);
    for (int i = 0; i < count; i++) {
      if (i != middle) lanes[i].add(others.removeAt(0));
    }
    for (int i = count - 1; i >= 0 && others.isNotEmpty; i--) {
      if (i != middle) lanes[i].add(others.removeAt(0));
    }
    if (others.isNotEmpty) lanes[middle].add(others.single);

    final track = (count, middle);
    final rowSurplus = size.height - _row * 2 - _gap;
    final colSurplus = math.max(
      0.0,
      size.width - _primary - (count - 1) * (_secondary + _gap),
    );
    final frame = _Frame(track, colSurplus, rowSurplus);
    final shares = _columns[track] ?? _defaults(track);
    double x = 0;
    Rect at(double start, double top, double w, double h) =>
        Rect.fromLTWH(rtl ? size.width - start - w : start, top, w, h);
    for (int i = 0; i < count; i++) {
      final lane = lanes[i];
      final w = count == 1
          ? size.width
          : (i == middle ? _primary : _secondary) + shares[i] * colSurplus;
      if (lane.length == 1) {
        frame.panes[lane.first] = at(x, 0, w, size.height);
      } else {
        final h = _row + rowSurplus * (_rows[(track, i)] ?? .5);
        frame.panes[lane.first] = at(x, 0, w, h);
        frame.handles.add((
          axis: Axis.vertical,
          index: i,
          rect: at(x, h, w, _gap),
        ));
        frame.panes[lane.last] = at(x, h + _gap, w, size.height - h - _gap);
      }
      x += w;
      if (i < count - 1) {
        frame.handles.add((
          axis: Axis.horizontal,
          index: i,
          rect: at(x, 0, _gap, size.height),
        ));
        x += _gap;
      }
    }
    return frame;
  }
}

class _Frame {
  _Frame(this.track, this.colSurplus, this.rowSurplus);
  final _Track track;
  final double colSurplus;
  final double rowSurplus;
  final panes = <DockStar, Rect>{};
  final handles = <_Handle>[];
}
