import 'dart:typed_data';

enum DraftEdit { context, insertion, deletion }

/// An exact source line including its original line ending (if any).
class DraftLine {
  const DraftLine(this.kind, this.raw, this.before, this.after);
  final DraftEdit kind;
  final String raw;
  final int? before;
  final int? after;
}

/// Local working-copy comparison only. Does not read Git, use a filesystem,
/// send patches to a provider, rebase a draft or grant permission to save it.
class DraftComparison {
  const DraftComparison._(this.lines, this.added, this.removed, this.limit);
  static const _same = DraftComparison._([], 0, 0, null);
  static const _large = DraftComparison._([], 0, 0, '文本过大，未生成对比。');
  static const _many = DraftComparison._([], 0, 0, '行数过多，未生成对比。');
  static const _complex = DraftComparison._([], 0, 0, '改动范围过大，未生成对比。');
  static const maxUnits = 128 * 1024;
  static const maxLines = 2500;
  static const maxCells = 300000;
  final List<DraftLine> lines;
  final int added;
  final int removed;
  final String? limit;

  static List<String>? _split(String text) {
    final result = <String>[];
    var from = 0;
    while (from < text.length) {
      if (result.length == maxLines) return null;
      final at = text.indexOf('\n', from);
      final to = at < 0 ? text.length : at + 1;
      result.add(text.substring(from, to));
      from = to;
    }
    return result;
  }

  /// Remove common edges before allocating a bounded LCS matrix. Interning
  /// lines makes each cell compare integers even on long repeated lines.
  static DraftComparison between(String saved, String draft) {
    if (saved == draft) return _same;
    if (saved.length > maxUnits || draft.length > maxUnits) return _large;
    final old = _split(saved);
    final next = _split(draft);
    if (old == null || next == null) return _many;
    var first = 0;
    while (first < old.length &&
        first < next.length &&
        old[first] == next[first]) {
      first++;
    }
    var endOld = old.length;
    var endNew = next.length;
    while (endOld > first &&
        endNew > first &&
        old[endOld - 1] == next[endNew - 1]) {
      endOld--;
      endNew--;
    }
    final stride = endNew - first + 1;
    final cells = (endOld - first + 1) * stride;
    if (cells > maxCells) return _complex;
    final symbols = <String, int>{};
    int symbol(String value) =>
        symbols.putIfAbsent(value, () => symbols.length);
    final a = old.map(symbol).toList(growable: false);
    final b = next.map(symbol).toList(growable: false);
    final lcs = Uint16List(cells);
    int pos(int x, int y) => (x - first) * stride + y - first;
    for (var x = endOld - 1; x >= first; --x) {
      for (var y = endNew - 1; y >= first; --y) {
        final p = pos(x, y);
        final down = lcs[p + stride];
        final right = lcs[p + 1];
        lcs[p] = a[x] == b[y]
            ? 1 + lcs[p + stride + 1]
            : down > right
            ? down
            : right;
      }
    }

    final output = <DraftLine>[];
    var x = 0, y = 0, added = 0, removed = 0;
    void unchanged() {
      output.add(DraftLine(DraftEdit.context, old[x], x + 1, y + 1));
      x++;
      y++;
    }

    while (x < first) {
      unchanged();
    }
    while (x < endOld || y < endNew) {
      if (x < endOld && y < endNew && a[x] == b[y]) {
        unchanged();
      } else if (y == endNew ||
          (x < endOld && lcs[pos(x + 1, y)] >= lcs[pos(x, y + 1)])) {
        output.add(DraftLine(DraftEdit.deletion, old[x], x + 1, null));
        x++;
        removed++;
      } else {
        output.add(DraftLine(DraftEdit.insertion, next[y], null, y + 1));
        y++;
        added++;
      }
    }
    while (x < old.length) {
      unchanged();
    }
    return DraftComparison._(List.unmodifiable(output), added, removed, null);
  }

  /// Compact only unchanged runs, never edits. Doubly-adjacent context merges.
  List<DraftLine?> withContext({int radius = 3}) {
    if (radius < 0) throw ArgumentError.value(radius);
    final result = <DraftLine?>[];
    var index = 0;
    while (index < lines.length) {
      if (lines[index].kind != DraftEdit.context) {
        result.add(lines[index++]);
        continue;
      }
      final from = index;
      while (index < lines.length && lines[index].kind == DraftEdit.context) {
        index++;
      }
      final prefix = from == 0 ? 0 : radius;
      final suffix = index == lines.length ? 0 : radius;
      if (index - from <= prefix + suffix) {
        result.addAll(lines.getRange(from, index));
      } else {
        result.addAll(lines.getRange(from, from + prefix));
        result.add(null);
        result.addAll(lines.getRange(index - suffix, index));
      }
    }
    return result;
  }
}
