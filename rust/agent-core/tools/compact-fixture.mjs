import assert from 'node:assert/strict';
import { lines, kotlin } from './kotlin-offline.mjs';
import { compactSource, units } from './compact-source.mjs';

const [root, lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/compact-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const { body, tests } = compactSource(root);
const main = String.raw`
fun main() {
    compactsLongToolOutputWithHeadAndTail()
    val names = listOf(null, "", "read", " \u001cReAd\u3000", "\u0085read", "WRITE", "edit",
        "pRoCeSS", "base", " Download ", "mcp", "mcp__read", "wrİte", "reading", "文件")
    val raw = listOf(
        null, "{}", """{"path":"fixture:A"}""", """{"path":""}""", """{"path":null}""",
        """{"path":1.20e+03}""", """{"path":false}""", """{"path":{}}""", """{"path":[1]}""",
        """{"path":"x\n\t\"\\\u4e2d😀"}""", """{"path":"x\ud800!"}""", """{"path":"\\ud800"}"""
    )
    val args = raw.map { it?.let { text -> Json.parseToJsonElement(text).jsonObject } }
    val inputs = buildList {
        add("")
        add("短文本😀")
        add("a\nb\rc\r\nd\n")
        add("\n\n")
        add("a\u0085b\u2028c\u2029d")
        for (n in 5..14) {
            add((0 until n).joinToString("\r\n") { "row-$it" })
            add((1 until n).joinToString("\r", postfix = "\r") { "line-$it" })
            add("\n".repeat(n-1))
        }
        for (limit in listOf(160,180,300,500,600)) {
            add("a".repeat(limit-1) + "😀end")
            add("文".repeat(limit))
            add("文".repeat(limit+1))
        }
        add("a\r\r\n\n\r\nx\ny\rz\n\n\nA\nB\nC\nD")
    }
    fun encoded(v: String?) = v?.let { JsonPrimitive(it).toString() } ?: "null"
    for ((i, name) in names.withIndex()) println(
        listOf("name",i,encoded(name),ContextWindowPolicy.compactThresholdFor(name)).joinToString("\t")
    )
    for ((i, text) in raw.withIndex()) println(listOf("args",i,encoded(text)).joinToString("\t"))
    for ((i, input) in inputs.withIndex()) println(listOf("output",i,encoded(input)).joinToString("\t"))
    for ((i, name) in names.withIndex()) {
        val digest = java.security.MessageDigest.getInstance("SHA-256")
        var count = 0
        for ((j, arg) in args.withIndex()) for ((k, text) in inputs.withIndex()) for (success in listOf(false,true)) {
            val compact = ContextWindowPolicy.compactToolOutput(name, arg, text, success)
            digest.mix(compact)
            count++
            if ((j == 2 && k == inputs.lastIndex) || (i == 2 && k == inputs.lastIndex && !success)) {
                println(listOf("exact",i,j,k,success,exactUnits(compact).hex()).joinToString("\t"))
            }
        }
        println(listOf("matrix",i,count,digest.digest().hex()).joinToString("\t"))
    }
}
`;
const source = [
  'import kotlinx.serialization.json.*', 'object ContextWindowPolicy {', body, '}',
  'private fun assertTrue(actual: Boolean) = check(actual)', lines(tests,136,147), units, main,
].join('\n');
const result = kotlin(lib, source);
assert.equal(result.split('\n').filter(s => s.startsWith('matrix\t')).length, 15);
assert.equal(result.split('\n').filter(s => s.startsWith('exact\t')).length, 41);
process.stdout.write(result);
