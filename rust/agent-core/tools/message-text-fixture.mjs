import assert from 'node:assert/strict';
import { kotlin, lines, pinned } from './kotlin-offline.mjs';
import { textDomain } from './message-text-source.mjs';
const [root, lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/message-text-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const { src } = textDomain(root);
const context = pinned(root, 'ContextWindowPolicyTest', '6cc9e454f8aa152a7835a66109f6fce13d12beb8');
const think = pinned(root, 'ProviderClientThinkTagTest', 'd36323d8c7fe42632db7450ebdfa31b4fa7124bb');
const cases = [
  '', '  ', 'normal 🌙', '  before <think>a</think> after  ', '<think>hidden</think>',
  '<think>unfinished', 'partial<think>x', 'a<think>1</think>b<think>2</think> c',
  '<think>data:image/xx</think> after', 'data:image/png;base64,AAAA',
  '前缀 ![图](data:image/png;base64,QQ==) 后缀',
  'x<img src="DATA:IMAGE/png;base64,QQ==">end',
  'x<IMG src=\'data:image/webp;base64,QQ==\'>end',
  'plain DATA:İMAGE/foo next', 'plain dAtA:ımAgE/x next', '<ıMg data:image/x>end',
  'left![valid](first) mid![unclosed data:image/x)tail',
  'left<img ![alt](data:image/x)tail', 'left![alt](<img src="data:image/x">tail',
  'data:image/y)![alt](data:image/x)end', 'data:image/x\u00a0more)tail',
  'unrelated <img alt="last"> older data:image/y next',
  '{"b64_json":"abc","n":1}', 'abc "B64_JSON" : "QQ==" end',
  '"b64_jſon":"test"', '"b64_json"', '"b64_json":', '"b64_json":null',
  '"b64_json":123, "next":"value"', '"b64_json":"bad\\"tail" suffix',
  '"b64_json":"data:image/k" other data:image/y)tail',
  'data:image/x "b64_json":"A" "b64_json":"B"',
  'x "b64_json" : "a"\nY "b64_json": "b"Z', 'DATA:VIDEO/unchanged',
  'data:ima', '"b64_jsonX"', 'data:image/', '![x](data:image/png)last<think>unfinished',
];
for (const delimiter of [')', '"', "'", '>', ' ', '\n', '\r', '\t']) {
  cases.push('head data:image/x' + delimiter + 'tail');
}
const encodings = [
  ['fixture', '{}'], ['', ''], [' π😊 ', ' \u001c\u00a0{"z":1.20e+04,"a":0}\t'],
  ['json"\n\\', '\n\t'], ['test', 'synthetic-non-json'],
  [Array.from({length: 32}, (_, i) => String.fromCharCode(i)).join(''), '{"raw":true}'],
  ['a/b<>&\u2028\u2029', '[]'], ['x', '\u0085'], ['x', '\u200b'],
];
// Encode fixtures as literal UTF-16 units: JSON's \f escape is not Kotlin.
const quote = text => '"' + text.split('').map(c =>
  '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0')).join('') + '"';
const source = [
  'import kotlinx.serialization.json.*', src,
  'fun assertTrue(ok: Boolean) = check(ok)',
  'fun assertFalse(ok: Boolean) = check(!ok)',
  'fun assertEquals(a: Any?, b: Any?) = check(a == b)',
  'fun main() {',
  lines(context, 12, 20),
  '    println("large\\t" + JsonPrimitive(sanitized))',
  '    run {', lines(think, 28, 30), '    }',
  String.raw`
    for (target in "data:image/<img\"b64_json\"".toSet()) {
        val matches = (0..65535).filter { it.toChar().equals(target, ignoreCase = true) }
        println("casefold\t" + target.code + "\t" + matches.joinToString(","))
    }
    fun emit(text: String) {
        val stripped = ProviderClient.stripThinkTags(text)
        println("text\t" + buildJsonArray {
            add(text); add(ContextWindowPolicy.assistantTextForContext(text)); add(stripped)
            add(ContextWindowPolicy.assistantTextForContext(stripped ?: text))
        })
    }
    fun encode(name: String, args: String) {
        println("encode\t" + buildJsonArray {
            add(name); add(args); add(TextToolCallCodec.encodeCall(name, args))
        })
    }
`,
  ...cases.map(text => '    emit(' + quote(text) + ')'),
  ...encodings.map(([name, args]) => '    encode(' + quote(name) + ', ' + quote(args) + ')'),
  String.raw`
    val fragments = listOf("中🌙", "![", "](", "<IMG", "data:image/X", "\"b64_json\"", ":\"v\"", ")", " ", "a")
    println("fragments\t" + JsonArray(fragments.map { JsonPrimitive(it) }))
    for (len in 0..4) {
        val hash = java.security.MessageDigest.getInstance("SHA-256")
        var count = 0
        fun visit(input: String, remaining: Int) {
            if (remaining > 0) {
                fragments.forEach { visit(input + it, remaining - 1) }
            } else {
                val result = ContextWindowPolicy.assistantTextForContext(input)
                hash.update((JsonPrimitive(result).toString() + "\n").toByteArray(Charsets.UTF_8))
                count++
            }
        }
        visit("", len)
        val hex = hash.digest().joinToString("") { "%02x".format(it) }
        println(listOf("matrix", len, count, hex).joinToString("\t"))
    }
`,
  '}',
].join('\n');
const result = kotlin(lib, source);
assert.equal(result.split('\n').filter(s => s.startsWith('text\t')).length, cases.length);
assert.equal(result.split('\n').filter(s => s.startsWith('encode\t')).length, encodings.length);
process.stdout.write(result);
