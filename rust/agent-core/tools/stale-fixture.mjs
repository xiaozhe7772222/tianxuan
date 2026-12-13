import { staleSample } from './stale-sample.mjs';
import assert from 'node:assert/strict';
import { lines, kotlin } from './kotlin-offline.mjs';
import { units } from './compact-source.mjs';
import { staleSource } from './stale-source.mjs';
const [root, lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/stale-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const { src, tests, code, details } = staleSource(root);
const suite = ['class StaleCases {', lines(tests,486,549), lines(tests,790,834), '}'].join('\n');
const cases = Array.from(suite.matchAll(/@Test\s+fun (\x60.+?\x60)\(\)/g), m=>m[1]);
assert.equal(cases.length,3);
const main = staleSample + String.raw`
    sample.forEachIndexed { i,m ->
        println(listOf("sample",i,m.serialType(),value(m)).joinToString("\t"))
    }
    val configs = listOf("on" to 4,"off" to 4,"details" to -1,"details" to 0,
        "details" to 1,"details" to 2,"details" to 4,"details" to Int.MAX_VALUE,
        "empty" to 0,"explicit" to 0)
    val examples = listOf(
        listOf(2,3,4,13,15,0), listOf(6,11,12,10,0), listOf(6,4,0,3,3,3,3),
        listOf(8,9,0), listOf(6,3,0,5), listOf(3,4,0,2,6), listOf(3,4,0,6,2),
        listOf(2,3,4,13,15), listOf(14,3,0), listOf(0,6,11,12,3,4,10,7,1,0,7,1),
        listOf(0,16,17,18,19,20,21,22,23,24,0), listOf(16,17,18,19,20,21,22,23,24,0,3,4,5),
        listOf(0,16,17,18,19,0,20,21,22,23,24), listOf(3,4,3,4,3,4,0),
        listOf(6,10,9,0,7,1,1,1,7,1), listOf(16,18,0,18,3,4,5,7,1)
    )
    for ((group,pair) in configs.withIndex()) {
        val (mode,count) = pair
        fun project(input: List<HarnessMessage>): List<HarnessMessage> {
            if (mode == "on" || mode == "off") return policy.projectForUsage(input,mode == "on")
            val selected = when(mode) {
                "empty" -> emptyMap()
                "explicit" -> mapOf("c" to ("edit" to withPath), "missing" to ("read" to withPath))
                else -> toolCallDetailsOf(input)
            }
            return policy.truncateStaleToolResults(input,selected,count)
        }
        fun mix(digest:java.security.MessageDigest,input:List<HarnessMessage>):String {
            val output = project(input)
            check(input.size == output.size)
            digest.update((if (input === output) 0 else 1).toByte())
            digest.update(input.size.toByte())
            val changes = mutableListOf<String>()
            for (i in input.indices) {
                val before = input[i]
                val after = output[i]
                if (before === after) continue
                check(before is ToolResult && after is ToolResult && before.copy(output=after.output) == after)
                changes.add(i.toString()+":"+after.output.length)
                digest.update((i+1).toByte())
                digest.mix(after.output)
            }
            digest.update(0.toByte())
            check((input === output) == changes.isEmpty())
            return changes.joinToString(",").ifEmpty { "-" }
        }
        val hash = java.security.MessageDigest.getInstance("SHA-256")
        var size = 0
        fun visit(input:List<HarnessMessage>, left:Int) {
            if (left == 0) {
                mix(hash,input)
                size++
            } else for (i in 0..7) visit(input+sample[i],left-1)
        }
        for (length in 0..4) visit(emptyList(),length)
        println(listOf("matrix",group,mode,count,size,hash.digest().hex()).joinToString("\t"))
        for (ids in examples) {
            val digest = java.security.MessageDigest.getInstance("SHA-256")
            val changed = mix(digest,ids.map { sample[it] })
            println(listOf("example",group,ids.joinToString(","),changed,digest.digest().hex()).joinToString("\t"))
        }
    }
}
`;
const source = [src, units, details, 'object ContextWindowPolicy {', code, '}',
  'fun assertTrue(message:String, actual:Boolean) = check(actual) { message }',
  suite.replaceAll('@Test',''), 'fun main() {', ...cases.map(name=>'    StaleCases().'+name+'()'), main].join('\n');
const output = kotlin(lib, source);
for (const [kind,count] of [['sample',25],['matrix',10],['example',160]]) {
  assert.equal(output.split('\n').filter(s=>s.startsWith(kind+'\t')).length,count);
}
process.stdout.write(output);
