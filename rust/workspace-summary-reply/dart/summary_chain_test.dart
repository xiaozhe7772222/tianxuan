// Independent expected results for the test tape. A missing payload is
// not a valid Unavailable packet, and a decoder error never stands for it.
import 'dart:typed_data';

import 'chain_vectors.dart';
import 'summary_reply.dart';

const a = 0x89abcdef;
const b = 0x80000001;
const expected = <(int, int, Reply?)>[
  (a, 1, Counts(3, 2, 1)),
  (a, 2, Unavailable()),
  (a, 2, null), // Independent rejection at local action 03.
  (a, 2, null), // Same route and same rejection, distinct action 04.
  (a, 3, Counts(0, 0, 0)),
  (a, 4, null),
  (a, 5, Unavailable()),
  (a, 6, null),
  (a, 7, Counts(256, 256, 255)),
  (a, 8, Unavailable()),
  (a, 9, null),
  (a, 10, null),
  (b, 1, null),
  (b, 2, null),
  (b, 3, null),
  (b, 4, null),
  (1, 1, null),
  (0xffffffff, 1, Counts(2, 0, 0)),
];

String digits(int value, int width) =>
    value.toRadixString(16).padLeft(width, '0');
String prefix(int index) {
  final (binding, round, _) = expected[index];
  final ordinal = (index + 1).toString().padLeft(2, '0');
  return '$ordinal ${digits(binding, 8)} ${digits(round, 4)} ';
}

// The same synthetic tick schedule, never taken from the incoming bytes.
Window context(int index) {
  final (binding, round, _) = expected[index];
  final tick = 0x0102030405060700 + 16 * round;
  return Window(
    binding: binding,
    round: round,
    confirmedMs: tick,
    nowMs: tick,
    expiresMs: tick + 8,
  );
}

bool accepts(List<String> rows) {
  if (rows.length != expected.length) return false;
  for (var i = 0; i < rows.length; i++) {
    final start = prefix(i);
    if (!rows[i].startsWith(start)) return false;
    final body = rows[i].substring(start.length);
    final want = expected[i].$3;
    if (want == null) {
      if (body != '-') return false;
      continue;
    }
    if ((body.length != 44 && body.length != 56) ||
        body.codeUnits.any(
          (n) => !(n >= 48 && n <= 57 || n >= 97 && n <= 102),
        )) {
      return false;
    }
    final data = Uint8List.fromList([
      for (var k = 0; k < body.length; k += 2)
        int.parse(body.substring(k, k + 2), radix: 16),
    ]);
    final actual = decode(context(i), data);
    if (want is Unavailable) {
      if (actual is! Unavailable) return false;
    } else if (want is Counts) {
      if (actual is! Counts ||
          actual.rows != want.rows ||
          actual.markedOwned != want.markedOwned ||
          actual.adjacentTies != want.adjacentTies) {
        return false;
      }
    } else {
      return false;
    }
  }
  return true;
}

String injected(int index, Reply wrong, {bool corrupt = false}) {
  // Used only to construct a counterexample, never to predict a good value.
  final forged = encode(context(index), wrong)!;
  if (corrupt) forged[7] = 1;
  return prefix(index) + forged.map((n) => digits(n, 2)).join();
}

void main() {
  final rows = syntheticTrace.split('\n');
  if (rows.removeLast() != '' || !accepts(rows))
    throw StateError('canonical transcript');
  var checks = 0;
  void reject(List<String> candidate) {
    if (accepts(candidate)) throw StateError('accepted counterexample $checks');
    checks++;
  }

  var complete = 0, unavailable = 0, silent = 0;
  for (var i = 0; i < rows.length; i++) {
    final next = (i + 1) % rows.length;
    reject([...rows]..removeAt(i));
    reject([...rows]..insert(i, rows[i]));
    reject([...rows]..[i] = rows[next]);
    if (i + 1 < rows.length) {
      reject(
        [...rows]
          ..[i] = rows[next]
          ..[next] = rows[i],
      );
    }
    final want = expected[i].$3;
    if (want == null) {
      silent++;
      // Even a perfectly formed same-route rejection cannot fill silence.
      reject([...rows]..[i] = injected(i, const Unavailable()));
    } else {
      if (want is Counts) {
        complete++;
      } else {
        unavailable++;
      }
      reject([...rows]..[i] = '${prefix(i)}-');
      reject(
        [...rows]
          ..[i] = injected(
            i,
            want is Counts ? const Unavailable() : const Counts(0, 0, 0),
          ),
      );
      reject([...rows]..[i] = injected(i, want, corrupt: true));
    }
  }
  if ((complete, unavailable, silent, checks) != (4, 3, 11, 103)) {
    throw StateError('action and mutation partition');
  }
  print('TXSR-CHAIN ${rows.length} $complete $unavailable $silent');
  print('TXSR-CHAIN-MUTATIONS rejected=$checks');
}
