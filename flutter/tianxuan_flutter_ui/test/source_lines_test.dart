import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/src/source_lines.dart';

Iterable<String> _strings(int max) sync* {
  yield '';
  if (max == 0) return;
  for (final suffix in _strings(max - 1)) {
    for (final value in ['a', '🧩', '\r', '\n']) {
      yield value + suffix;
    }
  }
}

void main() {
  test('each line and every UTF-16 offset in 21845 drafts agrees with LF splitting', () {
    var total = 0;
    for (final text in _strings(7)) {
      final lines = SourceLines(text);
      final rows = text.split('\n');
      if (lines.count != rows.length) fail('count: ' + text);
      var offset = 0;
      for (var line = 1; line <= rows.length; line++) {
        if (lines.start(line) != offset)
          fail('line start $line / $offset: $text');
        final units = rows[line - 1].length;
        for (var i = offset; i <= offset + units; i++) {
          if (lines.lineAt(i) != line) fail('offset $i / $line: $text');
        }
        offset += units + 1;
      }
      total++;
    }
    expect(total, 21845);
  });

  test(
    'sparse long lines and dense empty lines across index boundaries are exact',
    () {
      final body =
          'z' * 4094 +
          '\n' +
          'x' * 4096 +
          '\n' +
          '\n' * 300 +
          '🧩\r\n' +
          'q' * 12000;
      final lines = SourceLines(body);
      final starts = [0, for (final hit in '\n'.allMatches(body)) hit.end];
      expect(lines.count, starts.length);
      for (var i = 0; i < starts.length; i++) {
        expect(lines.start(i + 1), starts[i]);
        expect(lines.lineAt(starts[i]), i + 1);
        if (i > 0) expect(lines.lineAt(starts[i] - 1), i);
      }
      expect(lines.lineAt(body.length), starts.length);
    },
  );

  test(
    '4 MiB of LF retains the last empty line without truncating the count',
    () {
      const size = 4 * 1024 * 1024;
      final lines = SourceLines('\n' * size);
      expect(lines.count, size + 1);
      for (final offset in [0, 127, 128, 129, 4095, 4096, size - 1, size]) {
        expect(lines.start(offset + 1), offset);
        expect(lines.lineAt(offset), offset + 1);
      }
    },
  );

  test('bad line numbers and offsets are rejected rather than clamped', () {
    final lines = SourceLines('');
    expect(() => lines.start(0), throwsRangeError);
    expect(() => lines.start(2), throwsRangeError);
    expect(() => lines.lineAt(-1), throwsRangeError);
    expect(() => lines.lineAt(1), throwsRangeError);
    expect(lines.stats, '1 行  0 字符');
  });
}
