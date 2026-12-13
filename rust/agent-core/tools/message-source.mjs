// Only pure Kotlin DTOs and conversions. Package-qualified type names are
// shortened because all pinned fragments share one temporary source file.
import assert from 'node:assert/strict';
import { lines, pinned, pinnedAt } from './kotlin-offline.mjs';

export function domain(root) {
  const client = pinned(root, 'ProviderClient', '7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
  const messages = pinned(root, 'HarnessMessage', '9430f1f8c26b324c1e7454a82d1649c3bc1c59ef');
  const mapper = pinned(root, 'HarnessApiMapper', 'b4450af972db209550ebdb6306ee0c9135ea702f');
  const knowledge = pinned(root, 'knowledge/KnowledgeTurn', '7a430bf9c890b2572571214279024d744571cf18');
  const image = pinnedAt(root, 'core/model/src/main/java/top/wkbin/tianxuan/core/model/ToolImageRef.kt',
    '0b8fff334ad472dc246aa74db7abe35fc60baea9');
  const original = [
    lines(messages, 7, 195), lines(image, 11, 19), lines(knowledge, 12, 19),
    lines(client, 728, 743), lines(client, 807, 811),
  ].join('\n');
  const records = Array.from(original.matchAll(/data class (\w+)\(([\s\S]*?)\n\)/g), ([, name, params]) => {
    const fields = Array.from(params.matchAll(/^\s*(?:override )?val (\w+): (.+?)\s*$/gm), ([, key, spec]) => {
      const [type, fallback] = spec.replace(/,$/, '').split(' = ');
      return [key, type, fallback ?? null];
    });
    return { name, fields };
  });
  assert.deepEqual(records.map(x => x.fields.length), [10,5,9,4,12,6,12,6,5,6,3,2]);
  const cases = records.map(({ name, fields }) =>
    '    is ' + name + ' -> buildJsonArray { ' + fields.map(([field]) => 'add(value(x.' + field + '))').join('; ') + ' }'
  ).join('\n');
  const pure = original
    .replaceAll('top.wkbin.tianxuan.core.model.ToolImageRef', 'ToolImageRef')
    .replaceAll('top.wkbin.tianxuan.harness.knowledge.KnowledgeCitation', 'KnowledgeCitation');
  const src = [
    'import kotlinx.serialization.SerialName',
    'import kotlinx.serialization.Serializable',
    'import kotlinx.serialization.json.*',
    pure,
    lines(mapper, 2, 109),
    'private fun value(x: Any?): JsonElement = when (x) {',
    '    null -> JsonNull',
    '    is JsonObject -> JsonPrimitive(x.toString())',
    '    is Enum<*> -> JsonPrimitive(x.name)',
    '    is Boolean -> JsonPrimitive(x)',
    '    is Number -> JsonPrimitive(x)',
    '    is String -> JsonPrimitive(x)',
    '    is List<*> -> JsonArray(x.map { value(it) })',
    '    is Map<*, *> -> JsonArray(x.entries.map { value(listOf(it.key, it.value)) })',
    cases,
    '    else -> error("No field encoder for this type")',
    '}',
    'private fun assertEquals(expected: Any?, actual: Any?) = check(expected == actual)',
    'private fun assertTrue(actual: Boolean) = check(actual)',
  ].join('\n');
  return { src, records, client };
}

export function unit(tests, name, expected) {
  const methods = Array.from(tests.matchAll(/@Test\s+fun (\x60.+?\x60)\(\)/g), m => m[1]);
  assert.equal(methods.length, expected);
  const start = tests.indexOf('class ' + name + ' {');
  assert(start >= 0);
  const body = tests.slice(start).replaceAll('@Test', '');
  const run = methods.map(method => '    ' + name + '().' + method + '()').join('\n');
  return { body, run };
}
