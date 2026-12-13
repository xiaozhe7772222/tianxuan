// Emit one of two deterministic, binary, synthetic-only comparison streams.
// No project files, Android tools, JVM or network involved. See docs/syntax.md.
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import '../lib/src/syntax_lexer.dart';
import '../test/syntax_fixtures.dart';

const _caseCount = 345038;
final _alphabet = [
  '/',
  '*',
  '\\',
  '"',
  "'",
  String.fromCharCode(96),
  '\n',
  '-',
  '1',
  'A',
  '#',
];
Iterable<String> _short(int size) sync* {
  yield '';
  if (size > 0) {
    for (final rest in _short(size - 1)) {
      for (final c in _alphabet) {
        yield c + rest;
      }
    }
  }
}

Iterable<(String, String)> _inputs() sync* {
  for (final (_, ext, text, _) in syntaxExamples) {
    yield (ext, text);
  }
  final words = v046Keywords + ' ' + v046Types;
  for (final w in words.split(' ')) {
    yield ('kt', w + '(');
    yield ('kt', w + '9(');
  }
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
    'sql',
    'json',
    'kt',
    'md',
    'markdown',
    'txt',
    '.json',
    '',
    'not.A_PATH',
  ]) {
    yield (ext.toUpperCase(), '# fun\n-- if\t// return\n"key":0.4e+3\n+ item');
  }
  // Exhaust all 0..4-symbol drafts from the 11 delimiter/identifier units.
  for (final text in _short(4)) {
    for (final ext in ['kt', 'py', 'sql', 'JSON', 'md']) {
      yield (ext, text);
    }
  }
  // Include unpaired surrogates and each Unicode category in four contexts.
  for (var i = 0; i <= 0xffff; i++) {
    final ch = String.fromCharCode(i);
    yield ('kt', 'if' + ch + 'fun(');
    yield ('kt', ch + 'a(');
    yield ('json', '""' + ch + ':true' + ch + '1');
    yield ('markdown', ch + '#a');
  }
  final rand = Random(46);
  final pieces = [
    ..._alphabet,
    '\\',
    '/*',
    '*/',
    '//',
    '--',
    'if',
    'return',
    '_',
    'true',
    'false',
    'null',
    ':',
    ',',
    '㊣',
    'É',
    '📂',
    'e',
    '３',
    'A',
    '__',
    '№',
    '\r',
    '\r\n',
    '\t',
    '\u00a0',
    '\u3000',
    '🧩',
    '\uDFFF',
    '\uD800',
    ' ',
    '#',
    '\u1c8a',
    'xB',
    '```',
    '> ',
    '+ ',
    '>quote',
    'git',
    'void',
    '越',
    '(',
    '=>',
    ')',
    '"hello"',
    '()',
    '03',
    '2.0',
    '-42',
  ];
  final extensions = [
    'kt',
    'css',
    'yaml',
    'sql',
    'pY',
    'jSoN',
    'MD',
    'Markdown',
    'ZSH',
    'env',
    'xml',
  ];
  for (var i = 0; i < 2048; i++) {
    final size = rand.nextInt(81);
    yield (
      extensions[rand.nextInt(extensions.length)],
      List.generate(size, (_) => pieces[rand.nextInt(pieces.length)]).join(),
    );
  }
  for (final ext in ['kt', 'json', 'md']) {
    final header = ext == 'kt'
        ? 'if '
        : ext == 'json'
        ? 'null '
        : '# ';
    for (final n in [511999, 512000, 512001]) {
      yield (
        ext,
        header +
            '🧩' * ((n - header.length) ~/ 2) +
            ' ' * ((n - header.length) % 2),
      );
    }
  }
  for (final input in [
    ('kt', '1 ' * 256000),
    ('json', '-' * 512000),
    ('md', '#\n' * 256000),
    ('kt', 'A' * 512000),
    ('kt', '\n' * 512000),
    ('kt', '"foo"' * 102400),
  ]) {
    yield input;
  }
}

// Big-endian (DataOutputStream) framing. UTF-8 would replace lone surrogates.
final class _Writer {
  var _bytes = ByteData(65536);
  int _at = 0;
  void flush() {
    if (_at == 0) return;
    stdout.add(_bytes.buffer.asUint8List(0, _at));
    _bytes = ByteData(65536);
    _at = 0;
  }

  void u32(int value) {
    if (_at + 4 > _bytes.lengthInBytes) flush();
    _bytes.setUint32(_at, value);
    _at += 4;
  }

  void u16(int value) {
    if (_at + 2 > _bytes.lengthInBytes) flush();
    _bytes.setUint16(_at, value);
    _at += 2;
  }

  void u8(int value) {
    if (_at == _bytes.lengthInBytes) flush();
    _bytes.setUint8(_at++, value);
  }

  void text(String source) {
    u32(source.length);
    for (var i = 0; i < source.length; i++) {
      u16(source.codeUnitAt(i));
    }
  }

  void snapshot(SyntaxHighlight result) {
    u32(result.spanCount);
    for (final span in result.spans) {
      u32(span.start);
      u32(span.end);
      u32(span.argb);
      u16(span.style.weight ?? 0);
      u8(span.style.italic == true ? 1 : 0);
    }
  }
}

void main(List<String> args) {
  if (args.length != 1 ||
      !const {'--inputs', '--spans'}.contains(args.single) ||
      stdout.hasTerminal) {
    stderr.writeln(
      'dart tool/syntax_oracle_stream.dart --inputs|--spans | sha256sum',
    );
    exitCode = 64;
    return;
  }
  final writer = _Writer();
  final inputOnly = args.single == '--inputs';
  if (inputOnly) writer.u32(_caseCount);
  var count = 0;
  for (final (ext, text) in _inputs()) {
    if (inputOnly) {
      writer.text(ext);
      writer.text(text);
    } else {
      writer.snapshot(SyntaxHighlight(text, ext));
      writer.snapshot(SyntaxHighlight(text, ext, isDark: false));
    }
    count++;
  }
  if (count != _caseCount) throw StateError('Synthetic corpus size changed.');
  writer.flush();
}
