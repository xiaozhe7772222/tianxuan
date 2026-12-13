import assert from 'node:assert/strict';
import { kotlin, lines } from './kotlin-offline.mjs';
import { boundarySource } from './boundary-source.mjs';
const [root, lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/boundary-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const { prefix, code, tests } = boundarySource(root);
const suite = [
  'class BoundaryCases {',lines(tests,22,59),lines(tests,177,264),
  lines(tests,345,485),lines(tests,574,608),lines(tests,637,670),lines(tests,884,893),
].join('\n');
const methods = Array.from(suite.matchAll(/@Test\s+fun (\x60.+?\x60|\w+)\(\)/g), m => m[1]);
assert.equal(methods.length, 14);
const main = String.raw`
    val policy = ContextWindowPolicy
    val tokens = listOf(
        UserMessage("u0", 0, "abcdef"),
        AssistantText("a0", 1, "short", "why"),
        ToolCall("a", 2, HarnessTool.READ, buildJsonObject {}),
        ToolResult("r1", 3, "a", true, "0123456789"),
        ToolCall("b", 4, HarnessTool.MCP, Json.parseToJsonElement("{\"n\":1}").jsonObject, "xx"),
        ToolResult("r2", 5, "b", false, "失败记录"),
        SkillSuggestion("s", 6, "create", "skip", "ui", "not in history"),
        UserMessage("u1", 7, "", listOf("fixture:A")),
        CapabilityEvent("c", 8, CapabilityEvent.Kind.SKILL, "ui"),
        ModelSwitchEvent("m", 9, toLabel = "ui", toContextTokens = 8192),
        AssistantText("a1", 10, "<think>text</think>![x](data:image/x)end", "思考"),
        ToolResult("r3", 11, "missing", false, "orphan", imageDataUrl = "fixture:B"),
        UserMessage("u2", 12, "many", listOf("fixture:A", "fixture:B"))
    )
    tokens.forEachIndexed { i, m ->
        println(listOf("token", i, m.serialType(), value(m), policy.fixtureCost(m)).joinToString("\t"))
    }
    data class Config(val window:Int, val system:Int=0, val recent:Int=0,
        val reserve:Int?=0, val ratio:Int=100, val schema:Int=0, val mode:String="direct")
    val configs = listOf(
        Config(0), Config(-5), Config(1,schema=6700), Config(1), Config(2), Config(4), Config(7),
        Config(12), Config(24), Config(1601), Config(8,recent=1), Config(12,recent=6),
        Config(20001,system=100,ratio=75,reserve=null,schema=6700), Config(4,reserve=-8),
        Config(11,ratio=73,mode="ratio"), Config(11,recent=2,mode="tokens")
    )
    val examples = listOf(
        listOf(0,2,4,3,0,5), listOf(2,0,3,2), listOf(0,2,4,3,5,0,1),
        listOf(0,1,7,1,1,1,1,1,1), listOf(0,1,0,1,0,1,0,1),
        listOf(0,6,8,9,10,11,12), listOf(2,3), listOf(7,7,7), listOf(8,9,6),
        listOf(0,1,2,4,3,5,10,11,1), listOf(3,4,2,5,3), listOf(11,6,0,2,3)
    )
    configs.forEachIndexed { group, c ->
        fun cut(input: List<HarnessMessage>): Int = when (c.mode) {
            "ratio" -> policy.computeKeepFromIndex(input,c.window,c.system,
                ContextWindowPolicy.Retention.Ratio(c.ratio),c.reserve,c.schema)
            "tokens" -> policy.computeKeepFromIndex(input,c.window,c.system,
                ContextWindowPolicy.Retention.Tokens(c.recent),c.reserve,c.schema)
            else -> policy.computeKeepFromIndex(input,c.window,c.system,c.recent,c.reserve,c.ratio,c.schema)
        }
        val hash = java.security.MessageDigest.getInstance("SHA-256")
        var count = 0
        fun visit(sequence: List<HarnessMessage>, n: Int) {
            if (n > 0) {
                for (i in 0..7) visit(sequence + tokens[i], n - 1)
            } else {
                hash.update((cut(sequence).toString()+"\n").toByteArray(Charsets.UTF_8))
                count++
            }
        }
        for (length in 0..4) visit(emptyList(), length)
        val hex = hash.digest().joinToString("") { "%02x".format(it) }
        println(listOf("matrix",group,c.window,c.system,c.recent,c.reserve,c.ratio,c.schema,c.mode,count,hex).joinToString("\t"))
        for (ids in examples) {
            val expected = cut(ids.map { tokens[it] })
            println(listOf("example",group,ids.joinToString(","),expected).joinToString("\t"))
        }
    }
    val repeated = buildList<HarnessMessage> {
        repeat(100) { index ->
            add(UserMessage("u-$index", index * 2L, "request $index " + "a".repeat(300)))
            add(AssistantText("a-$index", index * 2L + 1, "answer $index " + "b".repeat(300)))
        }
    }
    for (cap in listOf(0, 400)) {
        println(listOf("cap",cap,policy.computeKeepFromIndex(repeated,18000,10,cap)).joinToString("\t"))
    }
}
`;
const source = [prefix, 'object ContextWindowPolicy {', code,
  'fun fixtureCost(m: HarnessMessage) = tokensOf(m)', '}',
  'fun assertTrue(message:String, actual:Boolean) = check(actual) { message }',
  suite.replaceAll('@Test',''), 'fun main() {',
  ...methods.map(name => '    BoundaryCases().'+name+'()'),main].join('\n');
const result = kotlin(lib, source);
assert.equal(result.split('\n').filter(s => s.startsWith('matrix\t')).length, 16);
assert.equal(result.split('\n').filter(s => s.startsWith('example\t')).length, 192);
process.stdout.write(result);
