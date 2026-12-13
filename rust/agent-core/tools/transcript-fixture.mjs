// Execute the pinned pure Kotlin sanitizer, not ProviderClient or the app.
// No network, live keys, databases, Gradle builds or tool implementations.
import assert from 'node:assert/strict';
import { kotlin, lines, pinned } from './kotlin-offline.mjs';

const [root, lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/transcript-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const client = pinned(root, 'ProviderClient', '7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
const tests = pinned(root, 'TranscriptSanitizerTest', 'e345b4fa1dec9f78aeb3f71e69d463d013baeb83');
const matrix = pinned(root, 'ProviderToolVisibilityMatrixTest', '40b6d6ec147d7214527fc1988eabb9a2e536477d');
assert.equal(client.match(/val sanitized = sanitizeApiTranscript\(messages\)/g).length, 2);
assert.equal(matrix.match(/val history = sanitizeApiTranscript\(messages\)/g).length, 1);
const methods = Array.from(tests.matchAll(/@Test\s+fun (\x60.+?\x60)\(\)/g), m => m[1]);
assert.equal(methods.length, 6);
// No JUnit dependency: retain the bodies, substitute assertion functions and
// record the six invocations. Also expose the unmodified owner predicate to
// the bounded matrix. Its failures are counted, not treated as passing tests.
const suite = tests.slice(tests.indexOf('class TranscriptSanitizerTest'))
  .replace('private fun assertValidProviderTranscript', 'fun assertValidProviderTranscript')
  .replaceAll('@Test', '').replaceAll('sanitizeApiTranscript(messages)', 'record(messages)');
assert.equal(suite.match(/record\(messages\)/g).length, methods.length);

const source = String.raw`
import java.security.MessageDigest
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.*

` + lines(client, 728, 811) + suite + String.raw`
private fun assertTrue(value: Boolean) = check(value)
private class Detached(message: String) : Exception(message)
private fun assertTrue(message: String, value: Boolean) {
    if (!value) throw Detached(message)
}
private fun assertEquals(expected: Any?, actual: Any?) = check(expected == actual)

private fun fields(messages: List<ApiMessage>) = JsonArray(messages.map { m ->
    buildJsonArray {
        add(m.role); add(m.content); add(m.reasoning_content)
        add(m.tool_calls?.let { calls ->
            JsonArray(calls.map { c ->
                buildJsonArray {
                    add(c.id); add(c.type); add(c.function.name); add(c.function.arguments)
                }
            })
        } ?: JsonNull)
        add(m.tool_call_id); add(JsonArray(m.imageUrls.map { JsonPrimitive(it) }))
    }
})
private var next = 0
private fun record(messages: List<ApiMessage>): List<ApiMessage> {
    val result = sanitizeApiTranscript(messages)
    println(listOf("original", ++next, fields(messages), fields(result)).joinToString("\t"))
    return result
}
private fun assistant(vararg ids: String) = ApiMessage("assistant", null, "r\n🌙",
    ids.map { ApiToolCall(it, "synthetic", ApiFunctionCall("fixture", "{ \"value\": 0 }")) },
    "outside", listOf("test:image-1", "test:image-2"))
private fun answer(id: String?) = ApiMessage("tool", "text\n🔍", "hidden", emptyList(), id, listOf("test:raw"))
fun main() {
    val tests = TranscriptSanitizerTest()
` + methods.map(method => '    tests.' + method + '()\n').join('') + String.raw`
    check(next == 6)
    val tokens = listOf(
        assistant("a", "b"), assistant("b", "a", "b"), assistant("", " ", "a"), assistant(),
        ApiMessage("user", "next"), ApiMessage("system"), answer("a"), answer("b"), answer(" "),
        answer(""), ApiMessage("tool", content = null, tool_call_id = null),
    )
    println("tokens\t" + fields(tokens))
    for (length in 0..4) {
        val digest = MessageDigest.getInstance("SHA-256")
        var count = 0
        var detached = 0
        fun visit(sequence: List<ApiMessage>) {
            if (sequence.size < length) {
                tokens.forEach { visit(sequence + it) }
            } else {
                val rows = sanitizeApiTranscript(sequence)
                try {
                    tests.assertValidProviderTranscript(rows)
                } catch (failure: Detached) {
                    detached++
                }
                val result = fields(rows)
                digest.update((result.toString() + "\n").toByteArray(Charsets.UTF_8))
                count++
            }
        }
        visit(emptyList())
        val hex = digest.digest().joinToString("") { "%02x".format(it) }
        println(listOf("matrix", length, count, detached, hex).joinToString("\t"))
    }
}
`;
const result = kotlin(lib, source);
assert.equal(result.split('\n').filter(line => line.startsWith('matrix\t')).length, 5);
process.stdout.write(result);
