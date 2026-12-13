import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/src/file_matches.dart';

FileMatches _scan(String source, String query) {
  final matches = FileMatches(source, query);
  while (!matches.complete) {
    matches.advance();
  }
  return matches;
}

Iterable<String> _strings(int maximum) sync* {
  yield '';
  if (maximum == 0) return;
  for (final suffix in _strings(maximum - 1)) {
    for (final unit in ['a', 'b', '\r', '\n']) {
      yield unit + suffix;
    }
  }
}

List<FileHit> _literal(String source, String query) {
  final result = <FileHit>[];
  if (query.isEmpty) return result;
  var offset = 0;
  while (offset <= source.length - query.length) {
    if (source.substring(offset, offset + query.length) != query) {
      offset++;
      continue;
    }
    // CodeEditorScreen counts LF only. Do not rewrite file contents before
    // deriving the expected coordinates, including the CR in a CRLF pair.
    final lines = source.substring(0, offset).split('\n');
    result.add((
      start: offset,
      end: offset + query.length,
      line: lines.length,
      column: lines.last.length + 1,
    ));
    offset += query.length;
  }
  return result;
}

void main() {
  test(
    'all 116025 short binary and CR/LF pairs match a direct substring oracle',
    () {
      final queries = _strings(3).toList();
      var checked = 0;
      for (final text in _strings(5)) {
        for (final query in queries) {
          final expected = _literal(text, query);
          final found = _scan(text, query);
          if (found.count != expected.length)
            fail('wrong count: $text / $query');
          for (var i = 0; i < expected.length; i++) {
            if (found.at(i) != expected[i])
              fail('wrong match $i: $text / $query');
          }
          checked++;
        }
      }
      expect(checked, 116025);
    },
  );

  test(
    'whitespace, metacharacters, CJK and emoji retain UTF-16 coordinates',
    () {
      const text = ' 🧩汉e\u0301  .*[ ]\n🧩🧩\rZ\r\n🧩\n';
      for (final needle in [
        '',
        ' ',
        '  ',
        '🧩',
        '汉',
        'é',
        'e\u0301',
        '.*',
        '[ ]',
        'Z',
        'z',
        '\n',
        '\r\n',
      ]) {
        final result = _scan(text, needle);
        expect(List.generate(result.count, result.at), _literal(text, needle));
      }
    },
  );

  test(
    'checkpoint jumps work in either direction around long gaps and CRLF',
    () {
      final body = 'xx\r\nxx🧩' * 90 + 'gap' * 1800 + '\rxx' * 142;
      final result = _scan(body, 'xx');
      final reference = _literal(body, 'xx');
      expect(result.count, reference.length);
      for (var i = reference.length - 1; i >= 0; i--) {
        expect(result.at(i), reference[i]);
      }
      expect(() => result.at(-1), throwsRangeError);
      expect(() => result.at(reference.length), throwsRangeError);
    },
  );

  test('4 MiB of one repeated unit is counted without truncation', () {
    const size = 4 * 1024 * 1024;
    final hits = FileMatches('a' * size, 'a')..advance();
    expect(hits.complete, isFalse);
    while (!hits.complete) {
      hits.advance();
    }
    expect(hits.count, size);
    expect(hits.at(size - 1), (
      start: size - 1,
      end: size,
      line: 1,
      column: size,
    ));
    expect(hits.at(128).start, 128);
    expect(hits.at(127).column, 128);
    hits.advance();
    expect(hits.count, size);
  });

  test(
    '4 MiB adversarial near-prefix and over-one-batch query finish exactly',
    () {
      const size = 4 * 1024 * 1024;
      final text = 'a' * size;
      final near = 'a' * 4096 + 'b';
      expect(_scan(text, near).count, 0);
      final long = 'a' * 65538 + 'b';
      final partial = FileMatches(text + 'b', long)..advance();
      expect(partial.complete, isFalse);
      expect(partial.count, 0);
      while (!partial.complete) {
        partial.advance();
      }
      expect(partial.count, 1);
      expect(partial.at(0).start, size - 65538);
    },
  );
}
