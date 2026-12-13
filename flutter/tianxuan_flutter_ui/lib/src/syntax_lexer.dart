import 'dart:typed_data';

/// Raw legacy ARGB values. The unstyled background is not a token.
enum SyntaxColor {
  base(0xffdce6f5, 0xff24292f),
  keyword(0xffff7b72, 0xffcf222e),
  type(0xffffa657, 0xff953800),
  string(0xffa5d6ff, 0xff0a3069),
  number(0xff79c0ff, 0xff0550ae),
  comment(0xff8b949e, 0xff6e7781),
  function(0xffd2a8ff, 0xff8250df);

  const SyntaxColor(this.dark, this.light);
  final int dark;
  final int light;
}

/// A null attribute is unspecified, not an instruction to clear inherited style.
enum SyntaxStyle {
  base(SyntaxColor.base),
  keyword(SyntaxColor.keyword, weight: 700),
  type(SyntaxColor.type),
  string(SyntaxColor.string),
  number(SyntaxColor.number),
  comment(SyntaxColor.comment, italic: true),
  function(SyntaxColor.function),
  jsonKey(SyntaxColor.type, weight: 500);

  const SyntaxStyle(this.color, {this.weight, this.italic});
  final SyntaxColor color;
  final int? weight;
  final bool? italic;
}

typedef SyntaxSpan = ({int start, int end, SyntaxStyle style, int argb});

/// A single immutable snapshot. This is a direct tokenization pass, NOT a
/// TextEditingController, an input formatter, or an editor scheduling policy.
///
/// Takes an extension, not a path. Offsets are half-open UTF-16 indices in
/// [text]. For nonempty input the first span is always the full default color.
/// All following spans are ordered non-overlapping overlays, never replacements.
final class SyntaxHighlight {
  SyntaxHighlight(this.text, String extension, {this.isDark = true}) {
    if (text.isEmpty || overLimit) return;
    final ext = extension.toLowerCase();
    switch (ext) {
      case 'json':
        _json();
      case 'md' || 'markdown':
        _markdown();
      default:
        _general(ext);
    }
  }

  static const maxLength = 500 * 1024;
  final String text;
  final bool isDark;
  bool get overLimit => text.length > maxLength;

  // Store two uint32s per overlay. No copied lexeme, widget, or per-token
  // object retained. A plain or oversized draft needs no span storage.
  static const _pageSize = 256;
  static const _styleBits = 3;
  static const _styleMask = (1 << _styleBits) - 1;
  final _pages = <Uint32List>[];
  int _count = 0;
  int get spanCount => text.isEmpty ? 0 : 1 + _count;

  void _emit(SyntaxStyle style, int start, int end) {
    assert(style.index <= _styleMask);
    assert(0 <= start && start < end && end <= text.length && !overLimit);
    final offset = (_count % _pageSize) * 2;
    if (offset == 0) _pages.add(Uint32List(_pageSize * 2));
    final page = _pages.last;
    page[offset] = (start << _styleBits) | style.index;
    page[offset + 1] = end;
    _count++;
  }

  SyntaxSpan _span(int start, int end, SyntaxStyle style) => (
    start: start,
    end: end,
    style: style,
    argb: isDark ? style.color.dark : style.color.light,
  );

  Iterable<SyntaxSpan> get spans sync* {
    if (text.isEmpty) return;
    yield _span(0, text.length, SyntaxStyle.base);
    for (var index = 0; index < _count; index++) {
      final page = _pages[index ~/ _pageSize];
      final offset = (index % _pageSize) * 2;
      final packed = page[offset];
      yield _span(
        packed >> _styleBits,
        page[offset + 1],
        SyntaxStyle.values[packed & _styleMask],
      );
    }
  }

  int _quotedEnd(int start, {required bool multiline}) {
    final quote = text.codeUnitAt(start);
    var at = start + 1;
    while (at < text.length) {
      final unit = text.codeUnitAt(at);
      if (unit == 0x5c && at + 1 < text.length) {
        at += 2; // Escapes take precedence even before LF.
      } else if (unit == quote) {
        return at + 1;
      } else if (unit == 0x0a && !multiline) {
        break;
      } else {
        at++;
      }
    }
    return at;
  }

  void _general(String ext) {
    final hash = _hashComments.contains(ext);
    var at = 0;
    while (at < text.length) {
      final start = at;
      final unit = text.codeUnitAt(at);
      if ((unit == 0x2f && text.startsWith('//', at)) ||
          (hash && unit == 0x23) ||
          (ext == 'sql' && unit == 0x2d && text.startsWith('--', at))) {
        final lf = text.indexOf('\n', at);
        at = lf < 0 ? text.length : lf;
        _emit(SyntaxStyle.comment, start, at);
      } else if (unit == 0x2f && text.startsWith('/*', at)) {
        // The original also accepts the overlapping delimiter in /*/.
        final stop = text.indexOf('*/', at + 1);
        at = stop < 0 ? text.length : stop + 2;
        _emit(SyntaxStyle.comment, start, at);
      } else if (unit == 0x22 || unit == 0x27 || unit == 0x60) {
        at = _quotedEnd(at, multiline: unit == 0x60);
        _emit(SyntaxStyle.string, start, at);
      } else if (_isDigit(unit)) {
        at++;
        while (at < text.length &&
            (_isDigit(text.codeUnitAt(at)) ||
                '.xXbBaAfFL_'.contains(text[at]))) {
          at++;
        }
        _emit(SyntaxStyle.number, start, at);
      } else if (unit == 0x5f || _isLetter(unit)) {
        at++;
        while (at < text.length && _identifierPart(text.codeUnitAt(at))) {
          at++;
        }
        // Longest entry in either v0.46.0 vocabulary is nine code units.
        final word = at - start <= 9 ? text.substring(start, at) : null;
        if (_keywords.contains(word)) {
          _emit(SyntaxStyle.keyword, start, at);
        } else if (_types.contains(word) ||
            (at - start > 1 && _isUpper(unit))) {
          _emit(SyntaxStyle.type, start, at);
        } else if (at < text.length && text.codeUnitAt(at) == 0x28) {
          _emit(SyntaxStyle.function, start, at);
        }
      } else {
        at++;
      }
    }
  }

  void _json() {
    var at = 0;
    while (at < text.length) {
      final start = at;
      final unit = text.codeUnitAt(at);
      if (unit == 0x22) {
        at = _quotedEnd(start, multiline: true);
        var look = at;
        while (look < text.length && _isWhitespace(text.codeUnitAt(look))) {
          look++;
        }
        final key = look < text.length && text.codeUnitAt(look) == 0x3a;
        _emit(key ? SyntaxStyle.jsonKey : SyntaxStyle.string, start, at);
      } else if (_isDigit(unit) || unit == 0x2d) {
        at++;
        while (at < text.length &&
            (_isDigit(text.codeUnitAt(at)) || '.eE+-'.contains(text[at]))) {
          at++;
        }
        _emit(SyntaxStyle.number, start, at);
      } else if (_isLetter(unit)) {
        at++;
        while (at < text.length && _isLetter(text.codeUnitAt(at))) {
          at++;
        }
        if (at - start <= 5 && _jsonWords.contains(text.substring(start, at))) {
          _emit(SyntaxStyle.keyword, start, at);
        }
      } else {
        at++;
      }
    }
  }

  void _markdown() {
    var start = 0;
    while (start < text.length) {
      final lf = text.indexOf('\n', start);
      final end = lf < 0 ? text.length : lf;
      var marker = start;
      while (marker < end && _isWhitespace(text.codeUnitAt(marker))) {
        marker++;
      }
      if (marker < end) {
        if (text.startsWith('#', marker)) {
          _emit(SyntaxStyle.keyword, start, end);
        } else if (text.startsWith('```', marker)) {
          _emit(SyntaxStyle.comment, start, end);
        } else if (text.startsWith('>', marker)) {
          _emit(SyntaxStyle.type, start, end);
        } else if (text.startsWith('- ', marker) ||
            text.startsWith('* ', marker) ||
            text.startsWith('+ ', marker)) {
          _emit(SyntaxStyle.keyword, start, marker + 2);
        }
      }
      start = end + 1;
    }
  }
}

const _hashComments = {
  'py',
  'sh',
  'bash',
  'zsh',
  'yaml',
  'yml',
  'toml',
  'conf',
  'env',
};
const _jsonWords = {'true', 'false', 'null'};

// dart format off
const _keywords = <String>{
  'if', 'else', 'for', 'while', 'do', 'break', 'continue', 'return', 'try',
  'catch', 'finally', 'throw', 'throws', 'new', 'this', 'super', 'class',
  'interface', 'enum', 'val', 'var', 'fun', 'def', 'import', 'from', 'as',
  'package', 'public', 'private', 'protected', 'internal', 'override', 'open',
  'abstract', 'final', 'const', 'let', 'function', 'async', 'await', 'yield',
  'export', 'default', 'struct', 'impl', 'trait', 'fn', 'pub', 'mut', 'use',
  'type', 'module', 'select', 'where', 'insert', 'update', 'delete',
  'and', 'or', 'not', 'in', 'is', 'null', 'nil', 'true', 'false', 'None',
  'True', 'False', 'self', 'echo', 'exit', 'case', 'esac', 'fi', 'then',
  'sudo', 'apt', 'npm', 'pip', 'git', 'cd', 'ls', 'mkdir', 'rm', 'cp', 'mv',
};
const _types = <String>{
  'Int', 'Long', 'Float', 'Double', 'String', 'Boolean', 'Char', 'Byte', 'Short',
  'Array', 'List', 'Map', 'Set', 'Unit', 'Any', 'void', 'int', 'long', 'float',
  'double', 'char', 'boolean', 'bool', 'str', 'list', 'dict', 'tuple', 'set',
  'number', 'string', 'any', 'unknown', 'never', 'object', 'i32',
  'i64', 'u32', 'u64', 'f32', 'f64', 'usize', 'isize',
};
// dart format on

// Kotlin Char works on individual UTF-16 code units, not Unicode scalars.
// Keep the ASCII path allocation-free. Cache non-ASCII classifications once
// per isolate, including unpaired surrogates, in a bounded 64 KiB table.
const _letter = 1, _digit = 2, _upper = 4, _seen = 8;
final _classes = Uint8List(1 << 16);
final _letterPattern = RegExp(r'^\p{L}$', unicode: true);
final _digitPattern = RegExp(r'^\p{Nd}$', unicode: true);
final _upperPattern = RegExp(r'^\p{Uppercase}$', unicode: true);

int _nonAscii(int unit) {
  final cached = _classes[unit];
  if (cached != 0) return cached;
  // These 16 UTF-16 units acquired letter properties after the reference
  // JVM's Unicode tables. Do not silently merge adjacent source tokens.
  if (unit == 0x088f ||
      unit == 0x0c5c ||
      unit == 0x0cdc ||
      (unit >= 0x1c89 && unit <= 0x1c8a) ||
      (unit >= 0xa7cb && unit <= 0xa7cf) ||
      unit == 0xa7d2 ||
      unit == 0xa7d4 ||
      (unit >= 0xa7da && unit <= 0xa7dc) ||
      unit == 0xa7f1) {
    return _classes[unit] = _seen;
  }
  final ch = String.fromCharCode(unit);
  return _classes[unit] =
      _seen |
      (_letterPattern.hasMatch(ch) ? _letter : 0) |
      (_digitPattern.hasMatch(ch) ? _digit : 0) |
      (_upperPattern.hasMatch(ch) ? _upper : 0);
}

bool _isLetter(int unit) => unit < 128
    ? (unit | 32) >= 0x61 && (unit | 32) <= 0x7a
    : (_nonAscii(unit) & _letter) != 0;
bool _isDigit(int unit) =>
    unit < 128 ? unit >= 0x30 && unit <= 0x39 : (_nonAscii(unit) & _digit) != 0;
bool _isUpper(int unit) =>
    unit < 128 ? unit >= 0x41 && unit <= 0x5a : (_nonAscii(unit) & _upper) != 0;
bool _identifierPart(int unit) =>
    unit == 0x5f || _isLetter(unit) || _isDigit(unit);

// Kotlin isWhitespace is not Dart trim: include U+001C..U+001F; exclude
// U+0085 and the byte order mark. CR and LF are distinct throughout.
bool _isWhitespace(int unit) =>
    (unit >= 9 && unit <= 13) ||
    (unit >= 0x1c && unit <= 0x20) ||
    unit == 0xa0 ||
    unit == 0x1680 ||
    (unit >= 0x2000 && unit <= 0x200a) ||
    unit == 0x2028 ||
    unit == 0x2029 ||
    unit == 0x202f ||
    unit == 0x205f ||
    unit == 0x3000;
