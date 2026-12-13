// Unit-level token estimates and output budgets only. No tool catalog,
// provider discovery, requests, image decoding or tool implementation.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { kotlin, lines, pinned } from './kotlin-offline.mjs';
import { unit } from './message-source.mjs';
import { windowSource } from './window-source.mjs';
const [root, lib, flag] = process.argv.slice(2);
assert(root && lib && (!flag || flag === '--rust-table'),
  'usage: node tools/token-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB [--rust-table]');
const { registry, policy, client, tests } = windowSource(root);
const responses = pinned(root, 'ResponsesApi', 'da999932f7b633318ba44156f766e12c582767e8');
const anthropic = pinned(root, 'AnthropicApi', '520b35b2fbd94a488668bd8c3a5c352160861878');
assert(lines(client, 412, 420).includes('effectiveMessages'));
assert(lines(responses, 369, 377).includes('max_output_tokens'));
assert(lines(anthropic, 416, 425).includes('DEFAULT_MAX_TOKENS'));
assert(lines(anthropic, 642, 642).includes('8192'));
const suite = unit('class TokenCases {\n' + lines(tests,60,70) + '}', 'TokenCases', 1);
const main = String.raw`
    check(Runtime.version().feature() == 21)
    val x = ContextWindowPolicy
    fun sha() = java.security.MessageDigest.getInstance("SHA-256")
    fun java.security.MessageDigest.hex() = digest().joinToString("") { "%02x".format(it) }
    val letters = (0..65535).filter { it.toChar().isLetterOrDigit() }
    println("letters\t" + letters.joinToString(","))
    val units = sha()
    for (n in 0..65535) {
        val raw = n.toChar().toString().repeat(36)
        val a = x.estimateTokens(raw)
        val b = x.estimateTokens(raw + "z")
        units.update((a.toString() + "\t" + b + "\n").toByteArray(Charsets.UTF_8))
    }
    println("units\t" + units.hex())
    for (s in listOf("", " ", "\u3000", "\u3000A", "ABCxyz012", "汉字！？", "가힣", "🌙", "𠀀",
        "\u001c", "\u0085", "١۲۳", "²Ⅳ", "àç", "a\u0301", "汉a! ", "\u2e7f\u2e80\u9fff\ua000",
        "\uabff\uac00\ud7af\ud7b0", "\ufeff\uff00\uffef\ufff0", "a\n\t .+π🌙", "，。！？：；（）")) {
        for (count in listOf(1, 3, 10, 151, 2049)) {
            println(listOf("text", JsonPrimitive(s), count, x.estimateTokens(s.repeat(count))).joinToString("\t"))
        }
    }
    val a = ApiToolCall("not-counted", function = ApiFunctionCall("fixture", "{\"a\":1}"))
    val b = ApiToolCall("id", "unused-type", ApiFunctionCall("中文", "{\"z\":1.20e+04}"))
    val inputs = listOf(ApiMessage("user"), ApiMessage("system", "中英 mixed 🌙"),
        ApiMessage("assistant", null, "reason…"), ApiMessage("assistant", "text", "", listOf(a,b)),
        ApiMessage("tool", "done", tool_call_id = "ignored"),
        ApiMessage("user", "url"), ApiMessage("user", "payload"), ApiMessage("user", "case"),
        ApiMessage("assistant", "combo", "r", listOf(b), imageUrls = emptyList()),
        ApiMessage("user", "edge"), ApiMessage("user", "not-data"))
    val imageSpecs = mapOf(
        5 to listOf(Triple("fixture:", "z", 6000), Triple("", "", 0)),
        6 to listOf(Triple("data:image/", "A", 4791)),
        7 to listOf(Triple("DATA:İMAGE/", "🌙", 2500)),
        8 to listOf(Triple("data:ımage/", "B", 6001), Triple("fixture:", "x", 1)),
        9 to listOf(Triple("data:image/", "A", 4792)),
        10 to listOf(Triple(" data:image/", "A", 9000)))
    val messages = inputs.mapIndexed { index, row ->
        val specs = imageSpecs[index].orEmpty()
        val message = row.copy(imageUrls = specs.map { it.first + it.second.repeat(it.third) })
        val data = buildJsonArray {
            add(row.role); add(row.content); add(row.reasoning_content)
            add(row.tool_calls?.let { calls -> JsonArray(calls.map { c -> buildJsonArray {
                add(c.id); add(c.type); add(c.function.name); add(c.function.arguments)
            }}) } ?: JsonNull)
            add(row.tool_call_id)
            add(JsonArray(specs.map { spec -> buildJsonArray { add(spec.first); add(spec.second); add(spec.third) } }))
        }
        println(listOf("message", index, data, x.estimateApiMessages(listOf(message))).joinToString("\t"))
        message
    }
    val windows = listOf(
        Triple(null, null, null), Triple(null, "deepseek-v4", "google"),
        Triple(null, "unknown", "anthropic"), Triple(null, "unknown", "unknown"),
        Triple(-1, "gemini", null), Triple(0, null, "claude"), Triple(1, null, null),
        Triple(32, null, null), Triple(2048, null, null), Triple(64000, null, null),
        Triple(2000001, null, null), Triple(Int.MAX_VALUE, null, null))
    val configs = listOf(null, -1, 0, 1, 8192, 1000000, Int.MAX_VALUE)
    val defaults = listOf(-7, 0, 1, 8192)
    for ((size, ids) in listOf(emptyList(), listOf(0), listOf(0,1,2,3,4), listOf(7,8,9), messages.indices.toList()).withIndex()) {
        val input = ids.map { messages[it] }
        for (schema in listOf(-1,0,1,6700,Int.MAX_VALUE)) {
            val hash = sha()
            var count = 0
            for ((context, model, provider) in windows) for (config in configs) for (default in defaults) {
                val normalized = x.normalizeOutputTokens(config, default)
                val output = x.outputBudget(config, default, input, context, model, provider, schema)
                hash.update((normalized.toString() + "\t" + output + "\n").toByteArray(Charsets.UTF_8))
                count++
            }
            println(listOf("matrix", size, ids.joinToString(","), schema, x.estimateApiMessages(input, schema),
                count, hash.hex()).joinToString("\t"))
        }
    }
}
`;
const source = ['import kotlinx.serialization.Serializable','import kotlinx.serialization.json.*',
  registry, lines(client,728,743), lines(client,807,811),
  'object ContextWindowPolicy {',lines(policy,28,28),lines(policy,88,88),lines(policy,283,299),
  lines(policy,321,361),'}','fun assertEquals(a:Any?, b:Any?) = check(a == b)',suite.body,
  'fun main() {',suite.run,main].join('\n');
const result = kotlin(lib, source);
const [first, ...rows] = result.split('\n');
assert(first.startsWith('letters\t'));
const ranges = [];
for (const item of first.slice('letters\t'.length).split(',')) {
  const unit = Number(item);
  const prev = ranges.at(-1);
  if (prev && prev[1] + 1 === unit) prev[1] = unit;
  else ranges.push([unit, unit]);
}
const hex = n => '0x' + n.toString(16).padStart(4,'0');
const table = ['// Generated by tools/token-fixture.mjs --rust-table on OpenJDK 21.',
  '// Kotlin Char.isLetterOrDigit over all 65,536 UTF-16 units, inclusive.',
  'pub(super) const LETTER_OR_DIGIT: &[(u16, u16)] = &[',
  ...ranges.map(([lo, hi]) => '    (' + hex(lo) + ', ' + hex(hi) + '),'),'];',''].join('\n');
if (flag === '--rust-table') {
  process.stdout.write(table);
} else {
  assert.equal(readFileSync(new URL('../src/context/jvm_letters.rs', import.meta.url), 'utf8'), table);
  assert.equal(rows.filter(row => row.startsWith('matrix\t')).length, 25);
  process.stdout.write(rows.join('\n'));
}
