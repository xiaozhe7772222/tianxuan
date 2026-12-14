import 'package:flutter_test/flutter_test.dart';
import 'package:tianxuan_flutter_ui/src/syntax_lexer.dart';

import 'syntax_fixtures.dart';

// Independent expected ARGB, weight and italic values from v0.46.0.
const _styles = <SyntaxStyle, (int dark, int light, int? weight, bool? italic)>{
  SyntaxStyle.base: (0xffdce6f5, 0xff24292f, null, null),
  SyntaxStyle.keyword: (0xffff7b72, 0xffcf222e, 700, null),
  SyntaxStyle.type: (0xffffa657, 0xff953800, null, null),
  SyntaxStyle.jsonKey: (0xffffa657, 0xff953800, 500, null),
  SyntaxStyle.string: (0xffa5d6ff, 0xff0a3069, null, null),
  SyntaxStyle.number: (0xff79c0ff, 0xff0550ae, null, null),
  SyntaxStyle.comment: (0xff8b949e, 0xff6e7781, null, true),
  SyntaxStyle.function: (0xffd2a8ff, 0xff8250df, null, null),
};

void _expectStyles(SyntaxHighlight result, String text, String expected) {
  expect(result.text, same(text));
  final all = result.spans.toList();
  expect(result.spanCount, all.length);
  expect(result.spans, orderedEquals(all));
  if (text.isEmpty) {
    expect(all, isEmpty);
    return;
  }
  expect(
    (all.first.style, all.first.start, all.first.end),
    (SyntaxStyle.base, 0, text.length),
  );
  final overlays = <String>[];
  var previous = 0;
  for (final span in all) {
    final (dark, light, weight, italic) = _styles[span.style]!;
    expect(span.argb, result.isDark ? dark : light);
    expect(span.style.weight, weight);
    expect(span.style.italic, italic);
    if (span.style == SyntaxStyle.base) continue;
    expect(span.start, greaterThanOrEqualTo(previous));
    expect(span.end, greaterThan(span.start));
    expect(span.end, lessThanOrEqualTo(text.length));
    previous = span.end;
    overlays.add('${span.style.name}:${span.start}-${span.end}');
  }
  expect(overlays.join(' '), expected);
  expect(all.length, 1 + overlays.length);
}

void main() {
  for (final (name, ext, text, overlays) in syntaxExamples) {
    test('both palettes: $name', () {
      final dark = SyntaxHighlight(text, ext);
      expect(dark.isDark, isTrue);
      _expectStyles(dark, text, overlays);
      final light = SyntaxHighlight(text, ext, isDark: false);
      expect(light.isDark, isFalse);
      _expectStyles(light, text, overlays);
    });
  }

  test('each v0.46.0 keyword and type outranks an immediate call', () {
    final keywords = v046Keywords.split(' ');
    final types = v046Types.split(' ');
    expect(keywords.toSet(), hasLength(87));
    expect(types.toSet(), hasLength(42));
    for (final word in [...keywords, ...types]) {
      final style = keywords.contains(word) ? 'keyword' : 'type';
      final input = '$word(';
      _expectStyles(
        SyntaxHighlight(input, ''),
        input,
        '$style:0-${word.length}',
      );
    }
  });

  test('all nine exact hash extensions, not paths or related languages', () {
    const source = '#if';
    for (final ext in [
      'py',
      'sh',
      'bash',
      'zsh',
      'yaml',
      'yml',
      'toml',
      'conf',
      'env',
    ]) {
      _expectStyles(
        SyntaxHighlight(source, ext.toUpperCase()),
        source,
        'comment:0-3',
      );
    }
    for (final ext in ['', 'pyw', 'fish', '.py', 'a.py', ' SH', 'env ']) {
      _expectStyles(SyntaxHighlight(source, ext), source, 'keyword:1-3');
    }
  });

  test('16 newer Unicode letters cannot join JVM 21 reference tokens', () {
    const units = [
      0x088f,
      0x0c5c,
      0x0cdc,
      0x1c89,
      0x1c8a,
      0xa7cb,
      0xa7cc,
      0xa7cd,
      0xa7ce,
      0xa7cf,
      0xa7d2,
      0xa7d4,
      0xa7da,
      0xa7db,
      0xa7dc,
      0xa7f1,
    ];
    for (final unit in units) {
      final text = 'if${String.fromCharCode(unit)}fun(';
      _expectStyles(
        SyntaxHighlight(text, 'kt'),
        text,
        'keyword:0-2 keyword:3-6',
      );
    }
  });

  for (final (ext, prefix, heading) in [
    ('kt', 'if ', false),
    ('json', 'null ', false),
    ('md', '# ', true),
  ]) {
    test('$ext: strict UTF-16 limit, including non-BMP inputs', () {
      expect(SyntaxHighlight.maxLength, 512000);
      for (final size in [511999, 512000, 512001]) {
        final tail = size - prefix.length;
        final text = prefix + '🧩' * (tail ~/ 2) + ' ' * (tail % 2);
        expect(text.length, size);
        final result = SyntaxHighlight(text, ext, isDark: false);
        final skipped = size > 512000;
        expect(result.overLimit, skipped);
        final end = heading ? size : prefix.length - 1;
        _expectStyles(result, text, skipped ? '' : 'keyword:0-$end');
      }
    });
  }

  test(
    '4 MiB of apparent tokens retains the source and only the base style',
    () {
      final text = '1 ' * (2 * 1024 * 1024);
      final result = SyntaxHighlight(text, 'kt');
      expect(result.overLimit, isTrue);
      _expectStyles(result, text, '');
    },
  );

  test('dense pages preserve all offsets and do not reuse a prior draft', () {
    for (final count in [255, 256, 257, 256000]) {
      final before = SyntaxHighlight('1 ' * count, 'kt');
      final after = SyntaxHighlight('#\n' * count, 'md');
      for (final (result, expected) in [
        (before, SyntaxStyle.number),
        (after, SyntaxStyle.keyword),
      ]) {
        expect(result.spanCount, count + 1);
        final spans = result.spans.iterator;
        expect(spans.moveNext(), isTrue);
        expect(spans.current.style, SyntaxStyle.base);
        for (var i = 0; i < count; i++) {
          if (!spans.moveNext()) fail('missing span $i');
          final span = spans.current;
          if (span.start != i * 2 ||
              span.end != i * 2 + 1 ||
              span.style != expected) {
            fail('wrong span $i: $span');
          }
        }
        expect(spans.moveNext(), isFalse);
      }
    }
  });
}
