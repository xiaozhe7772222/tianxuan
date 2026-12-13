// All 58 constructor fields, nested references, mapper cases and tool names.
import assert from 'node:assert/strict';
import { kotlin, pinned } from './kotlin-offline.mjs';
import { domain, unit } from './message-source.mjs';

const [root, lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/message-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const { src, records } = domain(root);
const tests = pinned(root, 'HarnessApiMapperTest', 'b0c1e7ab8a6a98f83444b6ccb0a9a6c66b771fdb');
const suite = unit(tests, 'HarnessApiMapperTest', 5);
const main = String.raw`
    val image = ToolImageRef("im", "fixture:0")
    val extra = ToolImageRef("im2", "fixture:1", "image/jpeg", 31, 47, "private-caption")
    val citation = KnowledgeCitation("doc", "private-title", "local", 17, "private-excerpt")
    val sample = listOf(
        SkillSuggestion("s1", 1, "create", "id", "description", "private-system"),
        SkillSuggestion("s2", 2, "update", "other", "desc", "private-edited", "trigger", "target", "reason", "applied"),
        CapabilityEvent("c1", 3, CapabilityEvent.Kind.SKILL, "local"),
        CapabilityEvent("c2", 4, CapabilityEvent.Kind.MCP, "fixture", "private-detail"),
        ModelSwitchEvent("m1", 5, toLabel = "new", toContextTokens = 12),
        ModelSwitchEvent("m2", 6, "old", "newer", 22, 79, true, 7, true),
        UserMessage("u1", 7, "hello"),
        UserMessage("u2", Long.MIN_VALUE, "你好🌙", listOf("fixture:A", "fixture:B", "fixture:A")),
        AssistantText("a1", 9, "done"),
        AssistantText("a2", Long.MAX_VALUE, "body", "reason", 9001, "local-model", "local-provider", 8, 13, 3, 29, listOf(citation)),
        ToolCall("t1", 11, HarnessTool.READ, buildJsonObject { put("path", "x.txt") }),
        ToolCall("t2", 12, HarnessTool.MCP, Json.parseToJsonElement("{\"z\":1.20e+04,\"a\":[null,\"\\n\"]}").jsonObject,
            "tool-think", "fixture_dynamic"),
        ToolCall("t3", 13, HarnessTool.BASE, buildJsonObject {}, null, ""),
        ToolResult("r1", 14, "t1", false, "boom"),
        ToolResult("r2", 15, "t2", true, "body", 51, true, "private-approval", false,
            listOf(image, extra), linkedMapOf("z" to "private-diff", "a" to "meta"), "private-image"),
        ToolResult("r3", 16, "t3", false, "deferred", approvalDeferred = true)
    )
    sample.forEach { m ->
        println(listOf("message", m.serialType(), value(m), value(HarnessApiMapper.toApiMessage(m))).joinToString("\t"))
    }
    HarnessTool.entries.forEach { tool ->
        val name = HarnessApiMapper.apiName(tool)
        println(listOf("tool", tool.name, name, HarnessApiMapper.toolByName(name).name).joinToString("\t"))
    }
}
`;
const result = kotlin(lib, [src, suite.body, 'fun main() {', suite.run, main].join('\n'));
assert.equal(result.split('\n').filter(s => s.startsWith('message\t')).length, 16);
assert.equal(result.split('\n').filter(s => s.startsWith('tool\t')).length, 31);
for (const { name, fields } of records) console.log(['fields', name, JSON.stringify(fields)].join('\t'));
process.stdout.write(result);
