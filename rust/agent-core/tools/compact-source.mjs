import assert from 'node:assert/strict';
import { pinned, lines } from './kotlin-offline.mjs';
import { windowSource } from './window-source.mjs';

export function compactSource(root) {
  const { policy, tests } = windowSource(root);
  const lane = pinned(root, 'subagent/SubagentLaneContracts', '7a40da627ffe07d9f850c34fb6c456a41ebfb10d');
  assert(lines(lane,319,323).includes('ContextWindowPolicy.compactToolOutput('));
  assert(lines(policy,248,256).includes('compactToolOutput(name, args, message.output, message.success)'));
  assert(lines(policy,966,973).includes('compactToolOutput(name, args, result.output, result.success)'));
  return { policy, tests, body: lines(policy,134,204) };
}

// Kotlin String.take may end on a single surrogate. Encoding to UTF-8 or via
// Java UTF_16BE would replace that value. Hash the exact Char sequence instead.
export const units = String.raw`
fun exactUnits(s: String): ByteArray {
    val bytes = ByteArray(s.length * 2)
    for ((index, unit) in s.withIndex()) {
        bytes[index * 2] = (unit.code ushr 8).toByte()
        bytes[index * 2 + 1] = unit.code.toByte()
    }
    return bytes
}
fun ByteArray.hex() = joinToString("") { "%02x".format(it) }
fun java.security.MessageDigest.mix(s: String) {
    update((s.length.toString() + ":").toByteArray(Charsets.US_ASCII))
    update(exactUnits(s))
}
`;
