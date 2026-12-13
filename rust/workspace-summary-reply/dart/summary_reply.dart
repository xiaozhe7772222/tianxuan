// Pure, synthetic TXSR v1 for native Dart VM/AOT. No platform channel,
// IO, permission, display decision, identity verification or replay gate.
import 'dart:typed_data';

/// Expected values come from the owner, never from the reply itself.
/// All times use the same monotonic elapsed-millisecond clock.
final class Window {
  const Window({
    required this.binding,
    required this.round,
    required this.confirmedMs,
    required this.nowMs,
    required this.expiresMs,
  });
  final int binding;
  final int round;
  final int confirmedMs;
  final int nowMs;
  final int expiresMs;

  // Short-circuit checks make the subtraction safe at both signed extrema.
  bool get _valid =>
      binding >= 1 &&
      binding <= 0xffffffff &&
      round >= 1 &&
      round <= 0xffff &&
      confirmedMs >= 0 &&
      nowMs >= confirmedMs &&
      expiresMs > nowMs &&
      expiresMs - confirmedMs <= 60000;
}

sealed class Reply {
  const Reply();
}

final class Unavailable extends Reply {
  const Unavailable();
}

final class Counts extends Reply {
  const Counts(this.rows, this.markedOwned, this.adjacentTies);
  final int rows;
  final int markedOwned;
  final int adjacentTies;

  bool get _valid =>
      rows >= 0 &&
      rows <= 256 &&
      markedOwned >= 0 &&
      markedOwned <= rows &&
      adjacentTies >= 0 &&
      (rows == 0 ? adjacentTies == 0 : adjacentTies < rows);
}

/// Null means invalid, never a valid unavailable result or an empty cursor.
Uint8List? encode(Window expected, Reply reply) {
  if (!expected._valid || (reply is Counts && !reply._valid)) {
    return null;
  }
  final bytes = Uint8List(reply is Counts ? 28 : 22);
  final data = ByteData.sublistView(bytes);
  data.setUint32(0, 0x54585352, Endian.big);
  bytes[4] = 1;
  bytes[5] = 1;
  bytes[6] = reply is Counts ? 0 : 1;
  // Byte 7 is reserved and remains zero.
  data.setUint32(8, expected.binding, Endian.big);
  data.setUint16(12, expected.round, Endian.big);
  data.setInt64(14, expected.expiresMs, Endian.big);
  if (reply is Counts) {
    data.setUint16(22, reply.rows, Endian.big);
    data.setUint16(24, reply.markedOwned, Endian.big);
    data.setUint16(26, reply.adjacentTies, Endian.big);
  }
  return bytes;
}

/// The supplied byte view, including its offset and length, is one packet.
/// Never decode a prefix of a larger packet or infer success from length.
Reply? decode(Window expected, Uint8List bytes) {
  if (!expected._valid || (bytes.length != 22 && bytes.length != 28)) {
    return null;
  }
  final data = ByteData.sublistView(bytes);
  if (data.getUint32(0, Endian.big) != 0x54585352 ||
      bytes[4] != 1 ||
      bytes[5] != 1 ||
      bytes[7] != 0 ||
      data.getUint32(8, Endian.big) != expected.binding ||
      data.getUint16(12, Endian.big) != expected.round ||
      data.getInt64(14, Endian.big) != expected.expiresMs) {
    return null;
  }
  if (bytes[6] == 1 && bytes.length == 22) {
    return const Unavailable();
  }
  if (bytes[6] != 0 || bytes.length != 28) {
    return null;
  }
  final result = Counts(
    data.getUint16(22, Endian.big),
    data.getUint16(24, Endian.big),
    data.getUint16(26, Endian.big),
  );
  return result._valid ? result : null;
}
