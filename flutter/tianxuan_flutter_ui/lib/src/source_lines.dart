/// Logical source lines, independent of visual wrapping. v0.46.0 counts LF
/// only; offsets and character totals use the original UTF-16 code units.
final class SourceLines {
  SourceLines(this.source) {
    var at = 0;
    while (true) {
      final lf = source.indexOf('\n', at);
      if (lf < 0) break;
      at = lf + 1;
      _count++;
      // Keep both dense runs of blank lines and long source lines bounded
      // without retaining a separate widget or string for every row.
      if (_count - _anchors.last.line >= 128 ||
          at - _anchors.last.offset >= 4096) {
        _anchors.add((line: _count, offset: at));
      }
    }
  }

  final String source;
  final _anchors = <({int line, int offset})>[(line: 1, offset: 0)];
  int _count = 1;
  int get count => _count;
  String get stats =>
      count.toString() + ' 行  ' + source.length.toString() + ' 字符';

  int _floor(int value, {required bool byOffset}) {
    var low = 0;
    var high = _anchors.length;
    while (low + 1 < high) {
      final mid = (low + high) ~/ 2;
      final point = _anchors[mid];
      if ((byOffset ? point.offset : point.line) <= value) {
        low = mid;
      } else {
        high = mid;
      }
    }
    return low;
  }

  int start(int line) {
    RangeError.checkValueInInterval(line, 1, count, 'line');
    final anchor = _anchors[_floor(line, byOffset: false)];
    var offset = anchor.offset;
    for (var row = anchor.line; row < line; row++) {
      offset = source.indexOf('\n', offset) + 1;
    }
    return offset;
  }

  int lineAt(int offset) {
    RangeError.checkValueInInterval(offset, 0, source.length, 'offset');
    final block = _floor(offset, byOffset: true);
    final anchor = _anchors[block];
    final end = block + 1 == _anchors.length
        ? count
        : _anchors[block + 1].line - 1;
    var row = anchor.line;
    var at = anchor.offset;
    while (row < end && at < offset) {
      final next = source.indexOf('\n', at) + 1;
      if (next > offset) break;
      row++;
      at = next;
    }
    return row;
  }
}
