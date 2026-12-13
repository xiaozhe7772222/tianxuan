import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/src/draft_comparison.dart';

void main() {
  test('all 7,225 small line-sequence pairs reconstruct exactly with minimal edits', () {
    final sequences = <List<String>>[[]];
    const symbols = ['a\n', 'b\n', '\n', '文🧭\r\n'];
    for (var length = 1; length <= 3; length++) {
      final prev = sequences.where((seq) => seq.length == length - 1).toList();
      for (final item in prev) {
        for (final token in symbols) {
          sequences.add([...item, token]);
        }
      }
    }
    int edits(List<String> x, List<String> y, int i, int j) {
      if (i == x.length) return y.length - j;
      if (j == y.length) return x.length - i;
      if (x[i] == y[j]) return edits(x, y, i + 1, j + 1);
      final insert = edits(x, y, i, j + 1);
      final remove = edits(x, y, i + 1, j);
      return 1 + (insert < remove ? insert : remove);
    }

    expect(sequences.length, 85);
    for (final x in sequences) {
      for (final y in sequences) {
        final before = x.join(), after = y.join();
        final result = DraftComparison.between(before, after);
        if (result.limit != null ||
            result.added + result.removed != edits(x, y, 0, 0)) {
          fail('non-minimal diff for: $x vs $y');
        }
        if (before == after) {
          expect(result.lines, isEmpty);
          continue;
        }
        final old = result.lines.where((e) => e.kind != DraftEdit.insertion);
        final fresh = result.lines.where((e) => e.kind != DraftEdit.deletion);
        if (old.map((e) => e.raw).join() != before ||
            fresh.map((e) => e.raw).join() != after) {
          fail('lost characters during reconstruction: $x vs $y');
        }
        if (old.indexed.any((e) => e.$1 + 1 != e.$2.before) ||
            fresh.indexed.any((e) => e.$1 + 1 != e.$2.after)) {
          fail('incorrect source line numbers: $x vs $y');
        }
      }
    }
  });

  test('preserves missing final newline, CRLF and empty file changes', () {
    final finalLine = DraftComparison.between('a\nb\n', 'a\nb');
    expect(finalLine.lines.map((e) => e.raw), ['a\n', 'b\n', 'b']);
    expect(DraftComparison.between('', '\n').added, 1);
    expect(DraftComparison.between('a\r\n', 'a\n').removed, 1);
    expect(DraftComparison.between('a\n', '').removed, 1);
  });

  test('context folding omits only unchanged lines', () {
    final saved = 'unchanged\n' * 80;
    final draft = 'unchanged\n' * 40 + 'first\nsecond\n' + 'unchanged\n' * 40;
    final view = DraftComparison.between(saved, draft).withContext();
    expect(view, hasLength(10));
    expect(view.first, isNull);
    expect(view.last, isNull);
    expect(
      view.nonNulls
          .where((e) => e.kind == DraftEdit.insertion)
          .map((e) => e.raw),
      ['first\n', 'second\n'],
    );
  });

  test('bounds matrix, line count and text before any incomplete preview', () {
    final values = [
      DraftComparison.between('a' * (DraftComparison.maxUnits + 1), 'x'),
      DraftComparison.between('\n' * (DraftComparison.maxLines + 1), 'x'),
      DraftComparison.between('a\n' * 600, 'b\n' * 600),
    ];
    for (final value in values) {
      expect(value.limit, isNotNull);
      expect(value.lines, isEmpty);
    }
    // A long common prefix is removed before sizing the matrix.
    final common = 'x\n' * 2000;
    expect(DraftComparison.between(common + 'a', common + 'b').limit, isNull);
  });
}
