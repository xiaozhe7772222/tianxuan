// Run directly with the native Dart VM or compile to a native executable.
// Throwing checks stay active in AOT mode (no dependency on Dart asserts).
import 'dart:typed_data';

import 'summary_reply.dart';

const int maximum = 0x7fffffffffffffff;
const int minimum = -maximum - 1;
const int t0 = 0x0102030405060700;
const int now = 0x0102030405060707;
const int end = 0x0102030405060708;
const good = '545853520101000089abcdeffedc0102030405060708000300020001';
const unavailable = '545853520101010089abcdeffedc0102030405060708';
const at = Window(
  binding: 0x89abcdef,
  round: 0xfedc,
  confirmedMs: t0,
  nowMs: now,
  expiresMs: end,
);

Window window({
  int binding = 0x89abcdef,
  int round = 0xfedc,
  int start = t0,
  int current = now,
  int until = end,
}) => Window(
  binding: binding,
  round: round,
  confirmedMs: start,
  nowMs: current,
  expiresMs: until,
);
Uint8List hex(String raw) => Uint8List.fromList([
  for (var i = 0; i < raw.length; i += 2)
    int.parse(raw.substring(i, i + 2), radix: 16),
]);
void put(Uint8List data, int position, int width, int value) {
  for (var n = 0; n < width; n++) {
    data[position + width - 1 - n] = value & 255;
    value = value >> 8;
  }
}

void check(bool ok, String label) {
  if (!ok) throw StateError(label);
}

bool same(Reply? a, Reply? b) {
  if (a is Counts && b is Counts) {
    return a.rows == b.rows &&
        a.markedOwned == b.markedOwned &&
        a.adjacentTies == b.adjacentTies;
  }
  return (a is Unavailable && b is Unavailable) || (a == null && b == null);
}

void verify(Window w, Reply expected, Uint8List reference) {
  final actual = encode(w, expected);
  if (actual == null || actual.length != reference.length)
    throw StateError('wire length');
  for (var i = 0; i < reference.length; i++) {
    if (actual[i] != reference[i]) throw StateError('wire byte $i');
  }
  check(same(decode(w, reference), expected), 'reply value');
}

void golden() {
  final vectors = <(Window, Reply, String)>[
    (at, const Counts(3, 2, 1), good),
    (at, const Unavailable(), unavailable),
    (
      window(
        binding: 0xffffffff,
        round: 0xffff,
        start: maximum - 60000,
        current: maximum - 1,
        until: maximum,
      ),
      const Counts(256, 256, 255),
      '5458535201010000ffffffffffff7fffffffffffffff0100010000ff',
    ),
    (
      window(binding: 1, round: 1, start: 0, current: 0, until: 1),
      const Counts(0, 0, 0),
      '54585352010100000000000100010000000000000001000000000000',
    ),
    (
      window(
        binding: 0x80000000,
        round: 0x8000,
        start: 0xffffffff,
        current: 0xffffffff,
        until: 0x100000000,
      ),
      const Counts(1, 0, 0),
      '54585352010100008000000080000000000100000000000100000000',
    ),
  ];
  for (final (w, reply, raw) in vectors) {
    final bytes = hex(raw);
    verify(w, reply, bytes);
    for (var offset = 1; offset <= 16; offset++) {
      final padded = Uint8List(offset + bytes.length + 1)
        ..fillRange(0, offset + bytes.length + 1, 0xaf);
      padded.setAll(offset, bytes);
      final view = Uint8List.sublistView(padded, offset, offset + bytes.length);
      check(same(decode(w, view), reply), 'nonzero offset');
      check(decode(w, padded) == null, 'extra bytes');
    }
    check(same(decode(w, bytes), reply), 'grammar is not a one-shot authority');
  }
}

void lengths() {
  for (final label in [good, unavailable]) {
    final bytes = hex(label);
    for (final length in [for (var i = 0; i <= 80; i++) i, 65558, 65564]) {
      final variant = Uint8List(length);
      variant.setRange(0, length < bytes.length ? length : bytes.length, bytes);
      check(
        (decode(at, variant) != null) == (length == bytes.length),
        'strict length',
      );
    }
    for (final tail in [good, unavailable]) {
      check(decode(at, hex(label + tail)) == null, 'concatenated packets');
    }
  }
}

void mutations() {
  var total = 0, allowed = 0;
  for (final raw in [good, unavailable]) {
    final bytes = hex(raw);
    for (var i = 0; i < bytes.length; i++) {
      final original = bytes[i];
      for (var v = 0; v <= 255; v++) {
        if (v == original) continue;
        bytes[i] = v;
        Counts? wanted;
        if (i >= 22) {
          int n(int k) => bytes[k] * 256 + bytes[k + 1];
          final r = n(22), m = n(24), t = n(26);
          if (r <= 256 && m <= r && t < (r == 0 ? 1 : r))
            wanted = Counts(r, m, t);
        }
        check(same(decode(at, bytes), wanted), 'single-byte mutation');
        if (wanted != null) {
          verify(at, wanted, bytes);
          allowed++;
        }
        total++;
      }
      bytes[i] = original;
    }
  }
  check(
    total == 12750 && allowed == 258,
    'valid mutated triples are not authenticated',
  );
}

void widths() {
  const expected = Counts(3, 2, 1);
  final bindingBytes = hex(good);
  for (var bit = 0; bit < 32; bit++) {
    for (final binding in [1 << bit, 0xffffffff ^ (1 << bit)]) {
      put(bindingBytes, 8, 4, binding);
      verify(window(binding: binding), expected, bindingBytes);
      check(decode(at, bindingBytes) == null, 'different binding');
    }
  }
  final roundBytes = hex(good);
  for (var bit = 0; bit < 16; bit++) {
    for (final round in [1 << bit, 0xffff ^ (1 << bit)]) {
      put(roundBytes, 12, 2, round);
      verify(window(round: round), expected, roundBytes);
      check(decode(at, roundBytes) == null, 'different round');
    }
  }
  final timeBytes = hex(good);
  for (var bit = 0; bit < 63; bit++) {
    final until = 1 << bit;
    final current = until - 1;
    put(timeBytes, 14, 8, until);
    verify(
      window(start: current, current: current, until: until),
      expected,
      timeBytes,
    );
    check(
      decode(
            window(start: current, current: current, until: until + 1),
            timeBytes,
          ) ==
          null,
      'different deadline',
    );
  }
  timeBytes[14] |= 0x80;
  check(decode(at, timeBytes) == null, 'negative deadline');
}

void contexts() {
  void invalid(Window w) {
    for (final (raw, value) in <(String, Reply)>[
      (good, const Counts(3, 2, 1)),
      (unavailable, const Unavailable()),
    ]) {
      check(
        encode(w, value) == null && decode(w, hex(raw)) == null,
        'invalid window',
      );
    }
  }

  for (final binding in [minimum, -1, 0, 0x100000000, 0x189abcdef, maximum]) {
    invalid(window(binding: binding));
  }
  for (final round in [minimum, -1, 0, 65536, 0x1fedc, maximum]) {
    invalid(window(round: round));
  }
  for (final (start, current, until) in [
    (minimum, 0, maximum),
    (-1, 0, 1),
    (0, -1, 1),
    (1, 0, 2),
    (0, 0, 0),
    (0, 1, 1),
    (0, 2, 1),
    (0, 0, 60001),
    (0, 0, maximum),
    (0, 1, minimum),
    (maximum - 1, maximum, maximum),
    (maximum, maximum, maximum),
    (t0, end, end),
    (end - 60001, now, end),
  ]) {
    invalid(window(start: start, current: current, until: until));
  }
  verify(window(start: end - 60000), const Unavailable(), hex(unavailable));
  for (final wrong in [
    window(binding: at.binding - 1),
    window(round: at.round - 1),
    window(until: end + 1),
  ]) {
    for (final label in [good, unavailable]) {
      check(decode(wrong, hex(label)) == null, 'valid but unrelated context');
    }
  }
}

void words() {
  final bytes = hex(good);
  var total = 0, valid = 0;
  for (var v = 0; v <= 65535; v++) {
    for (final (r, m, t, ok) in [
      (v, 0, 0, v <= 256),
      (256, v, 0, v <= 256),
      (256, 0, v, v < 256),
    ]) {
      final expected = Counts(r, m, t);
      put(bytes, 22, 2, r);
      put(bytes, 24, 2, m);
      put(bytes, 26, 2, t);
      if (ok) {
        verify(at, expected, bytes);
        valid++;
      } else {
        check(
          encode(at, expected) == null && decode(at, bytes) == null,
          'count bounds',
        );
      }
      total++;
    }
  }
  for (final bad in const [
    Counts(0, 1, 0),
    Counts(0, 0, 1),
    Counts(1, 0, 1),
    Counts(2, 3, 0),
    Counts(2, 0, 2),
  ]) {
    check(encode(at, bad) == null, 'invalid relationship');
  }
  // Dart accepts wider signed input than Rust's typed count structure.
  for (final v in [minimum, -1, 65536, 65537, maximum]) {
    for (final bad in [Counts(v, 0, 0), Counts(1, v, 0), Counts(1, 0, v)]) {
      check(encode(at, bad) == null, 'reject before narrowing');
    }
  }
  check(total == 196608 && valid == 770, 'every wire word');
}

void legal() {
  final reference = hex(good);
  var n = 0;
  for (var rows = 0; rows <= 256; rows++) {
    put(reference, 22, 2, rows);
    for (var marked = 0; marked <= rows; marked++) {
      put(reference, 24, 2, marked);
      for (var ties = 0; ties < (rows == 0 ? 1 : rows); ties++) {
        put(reference, 26, 2, ties);
        verify(at, Counts(rows, marked, ties), reference);
        n++;
      }
    }
  }
  check(n == 5658113, 'every permitted triple');
}

// Same deterministic word sequence as the Rust suite. Check actual bytes
// individually, with a run label only for convenient comparison.
void crossLanguage() {
  var digest = 0x811c9dc5, total = 0, octets = 0;
  for (var n = 1; n <= 65535; n++) {
    final round = (n * 40503) & 0xffff;
    final until = ((n & 0x7fff) << 48) | (n << 32) | ((n ^ 0x5a5a) << 16) | n;
    final w = window(
      binding: ((n ^ 0xa5a5) << 16) | n,
      round: round,
      start: until - 60000,
      current: until - 1,
      until: until,
    );
    final r = n % 257, m = (n * 17) % (r + 1), t = (n * 61) % (r == 0 ? 1 : r);
    for (final status in [0, 1]) {
      final words = [
        n ^ 0xa5a5,
        n,
        round,
        n & 0x7fff,
        n,
        n ^ 0x5a5a,
        n,
        if (status == 0) ...[r, m, t],
      ];
      final expected = Uint8List.fromList([
        84,
        88,
        83,
        82,
        1,
        1,
        status,
        0,
        for (final word in words) ...[word ~/ 256, word % 256],
      ]);
      final Reply reply = status == 0 ? Counts(r, m, t) : const Unavailable();
      verify(w, reply, expected);
      for (final b in encode(w, reply)!) {
        digest = ((digest ^ b) * 0x01000193) & 0xffffffff;
        octets++;
      }
      total++;
    }
  }
  check(
    total == 131070 && octets == 3276750 && digest == 0x3fbf5088,
    'canonical tape',
  );
  print(
    'TXSR-CROSS $total $octets ${digest.toRadixString(16).padLeft(8, '0')}',
  );
}

void main() {
  crossLanguage();
  golden();
  lengths();
  mutations();
  widths();
  contexts();
  words();
  legal();
  print(
    'TXSR v1 OK: 5 golden + 80 views, 12750 mutations (258 structurally valid), 196608 count words (770 valid), 5658113 legal triples.',
  );
}
