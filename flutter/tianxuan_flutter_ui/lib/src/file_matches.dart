import 'dart:typed_data';

/// One-based source line and UTF-16 column. The half-open offset range can be
/// handed directly to Flutter's TextSelection without normalizing the draft.
typedef FileHit = ({int start, int end, int line, int column});

/// Exact non-overlapping literal matches. KMP's failure links bound the work
/// even for a document and query that share a long, repeated prefix.
final class FileMatches {
  FileMatches(this.source, this.query)
    : _prefix = Uint32List(query.length <= source.length ? query.length : 0);

  final String source;
  final String query;
  final Uint32List _prefix;
  int _compiled = 1;
  int _border = 0;
  late final _Cursor _scan = _Cursor(this);
  final _anchors = <({int index, FileHit hit})>[];
  int _count = 0;
  int get count => _count;
  bool get complete =>
      query.isEmpty ||
      query.length > source.length ||
      _scan.offset == source.length;

  /// Each step compares a single pair of UTF-16 units. The caller can yield
  /// after each batch and abandon the cursor on query or document changes.
  void advance() {
    if (complete) return;
    for (var step = 0; step < 32768; step++) {
      if (_compiled < query.length) {
        if (query.codeUnitAt(_compiled) == query.codeUnitAt(_border)) {
          _prefix[_compiled++] = ++_border;
        } else if (_border > 0) {
          _border = _prefix[_border - 1];
        } else {
          _compiled++;
        }
        continue;
      }
      if (_scan.step()) {
        // Sparse where matches are dense; short replays across sparse gaps.
        if (_anchors.isEmpty ||
            _count - _anchors.last.index >= 128 ||
            _scan.start - _anchors.last.hit.start >= 4096) {
          _anchors.add((index: _count, hit: _scan.hit));
        }
        _count++;
      }
      if (_scan.offset == source.length) return;
    }
  }

  FileHit at(int index) {
    if (index < 0 || index >= _count) {
      throw RangeError.index(index, this, 'index', null, _count);
    }
    var low = 0;
    var high = _anchors.length;
    while (low + 1 < high) {
      final middle = (low + high) ~/ 2;
      if (_anchors[middle].index <= index) {
        low = middle;
      } else {
        high = middle;
      }
    }
    final anchor = _anchors[low];
    if (index == anchor.index) return anchor.hit;
    final replay = _Cursor(this, anchor.hit);
    var next = anchor.index;
    while (replay.offset < source.length) {
      if (replay.step() && next++ == index) return replay.hit;
    }
    throw StateError('Inconsistent in-memory match index');
  }
}

final class _Cursor {
  _Cursor(this.index, [FileHit? anchor])
    : _base = anchor?.start ?? 0,
      offset = anchor?.start ?? 0,
      _line = anchor?.line ?? 1,
      _column = anchor?.column ?? 1;

  final FileMatches index;
  final int _base;
  int offset;
  int _line;
  int _column;
  int _matched = 0;

  int get start => offset - index.query.length;
  FileHit get hit => (start: start, end: offset, line: _line, column: _column);

  bool step() {
    final source = index.source;
    final query = index.query;
    if (source.codeUnitAt(offset) == query.codeUnitAt(_matched)) {
      _matched++;
    } else if (_matched > 0) {
      _matched = index._prefix[_matched - 1];
      return false;
    }
    offset++;
    // Track the start of the trailing query-sized window, not the end.
    // This also handles CRLF, lone CR, LF and surrogate pairs at anchors.
    final before = start - 1;
    if (before >= _base) {
      final unit = source.codeUnitAt(before);
      if (unit == 13 || unit == 10) {
        if (unit != 10 || before == 0 || source.codeUnitAt(before - 1) != 13)
          _line++;
        _column = 1;
      } else {
        _column++;
      }
    }
    if (_matched != query.length) return false;
    _matched = 0;
    return true;
  }
}
