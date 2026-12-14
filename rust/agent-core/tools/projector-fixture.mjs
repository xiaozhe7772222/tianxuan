// Build only historical DTOs and the pure projector. Do not run a request,
// compactor, image decoder, executor, network or Android component.
import assert from 'node:assert/strict';
import { kotlin, lines, pinned } from './kotlin-offline.mjs';
import { domain, unit } from './message-source.mjs';
import { textDomain } from './message-text-source.mjs';

const [root, lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/projector-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const dto = domain(root);
const text = textDomain(root);
const tests = pinned(root, 'session/ApiMessageProjectorTest', 'c200e5d85c385ebbc0b2ace7262c0ca259a92cad');
const suite = unit(tests, 'ApiMessageProjectorTest', 3);
const assembler = pinned(root, 'session/ApiContextAssembler', '3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const replay = pinned(root, 'compaction/CompactionSummarizer', '32e72e3f4f92cb122ae52971931b946af98ba2d2');
assert(lines(assembler,230,235).includes('recallSuffixes = compactedContext.recallBlocks'));
assert(lines(replay,248,253).includes('recallSuffixes = requestContext.recallBlocks'));
const main = String.raw`
    val empty = buildJsonObject {}
    val args = Json.parseToJsonElement("{\"z\":1.20e+04,\"a\":0}").jsonObject
    val tokens = listOf(
        UserMessage("u", 0, "question", listOf("fixture:A", "fixture:B")),
        AssistantText("s", 1, "<think>stripped</think>before data:image/x)after", "r-main"),
        AssistantText("s2", 2, "<think>fixture only</think>"),
        ToolCall("a", 3, HarnessTool.READ, empty, "r-a"),
        ToolCall("b", 4, HarnessTool.MCP, args, "r-b", "fixture_dynamic"),
        ToolCall("a", 5, HarnessTool.BASE, empty, "", "fixture-later"),
        ToolResult("r1", 6, "a", true, "yes", imageDataUrl = "fixture:image"),
        ToolResult("r2", 7, "b", false, "no", imageDataUrl = "fixture:rejected"),
        SkillSuggestion("ui", 8, "create", "private-skill", "private-desc", "private-prompt"),
        ToolResult("r3", 9, "orphan", false, "no owner"),
        CapabilityEvent("ui2", 10, CapabilityEvent.Kind.MCP, "private-capability"),
        ModelSwitchEvent("ui3", 11, toLabel = "private-profile", toContextTokens = 4000),
        UserMessage("u2", 12, "blank suffix"),
        ToolResult("r4", 13, "f", true, "empty image", imageDataUrl = ""),
        ToolCall("f", 14, HarnessTool.READ, empty, null, ""),
        ToolCall("z", 15, HarnessTool.READ, empty, "unanswered-reason"),
        UserMessage("u3", 16, ""),
        AssistantText("s3", 17, "text", ""),
        ToolResult("r5", 18, "a", false, "paused", awaitingApproval = true, approvalRequestId = "private-id"),
        ToolCall("k", 19, HarnessTool.MCP, args, null, "fixture\"\nmarker"),
        ToolResult("r6", 20, "k", true, "no image"),
        ToolResult("r7", 21, "k", false, "deferred", approvalDeferred = true),
    )
    val suffixes = linkedMapOf("u" to " \n召回🌙 ", "u2" to "\u001c\u00a0", "a" to "private-ignore")
    tokens.forEachIndexed { index, m ->
        println(listOf("token", index, m.serialType(), value(m)).joinToString("\t"))
    }
    println("suffixes\t" + value(suffixes))
    val cases = listOf(
        listOf(8,10,11), listOf(0,8,1,3,4,6,7,12,16), listOf(2,15,4,7),
        listOf(15,4,7), listOf(6,3,6,5,6), listOf(17,3,4,6,7),
        listOf(14,13,19,20), listOf(3,18,19,21), listOf(1,8,3,6),
        listOf(0,10,9,11,12,16), listOf(2,15,15), listOf(1,3,11,4,6,7)
    )
    for (mode in ToolCallMode.entries) for (vision in listOf(false, true)) {
        fun project(input: List<HarnessMessage>) = value(ApiMessageProjector.project(input, mode, vision, suffixes))
        for (sequence in cases) {
            val result = project(sequence.map { tokens[it] })
            println(listOf("example", mode, vision, sequence.joinToString(","), result).joinToString("\t"))
        }
        for (length in 0..4) {
            val digest = java.security.MessageDigest.getInstance("SHA-256")
            var count = 0
            fun visit(sequence: List<HarnessMessage>) {
                if (sequence.size < length) {
                    for (i in 0..9) visit(sequence + tokens[i])
                } else {
                    digest.update((project(sequence).toString() + "\n").toByteArray(Charsets.UTF_8))
                    count++
                }
            }
            visit(emptyList())
            val hex = digest.digest().joinToString("") { "%02x".format(it) }
            println(listOf("matrix", mode, vision, length, count, hex).joinToString("\t"))
        }
    }
}
`;
const result = kotlin(lib, [dto.src, text.src, lines(dto.client,661,661), lines(text.projector,31,185),
  suite.body, 'fun main() {', suite.run, main].join('\n'));
const rows = result.trimEnd().split('\n');
assert.equal(rows.filter(s => s.startsWith('token\t')).length, 22);
assert.equal(rows.filter(s => s.startsWith('example\t')).length, 72);
assert.equal(rows.filter(s => s.startsWith('matrix\t')).length, 30);
process.stdout.write(result);
