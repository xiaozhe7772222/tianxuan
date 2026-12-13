import assert from 'node:assert/strict';
import { lines, pinned, kotlin } from './kotlin-offline.mjs';
import { boundarySource } from './boundary-source.mjs';
import { staleSource } from './stale-source.mjs';
import { staleSample } from './stale-sample.mjs';
const [root, lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/pre-fold-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const boundary = boundarySource(root);
const stale = staleSource(root);
const assembler = pinned(root, 'session/ApiContextAssembler', '3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
// Compile only the original pure pre-fold statements; no class construction,
// prompt generation, storage access, side effects, or provider invocation.
const setup = String.raw`
data class ModelFields(val compactionKeepRecentTokens:Int?, val compactionReserveTokens:Int?)
data class LayerFields(val summaryLayer:String,val recallBlocks:Map<Int,String>)
data class Config(val budget:Int,val enabled:Boolean=true,val ratio:Int=100,val schema:Int=0,
    val keep:Int?=null,val reserve:Int?=0,val prompt:String="",val summary:String="",val blocks:List<String> = emptyList())
fun evaluate(c:Config,input:List<HarnessMessage>):String {
    val systemPrompt = c.prompt
    val compactedContext = LayerFields(c.summary,c.blocks.withIndex().associate { it.index to it.value })
    val compactionEnabled = c.enabled
    val model = ModelFields(c.keep,c.reserve)
    val budgetTokens = c.budget
    val foldingRatioPercent = c.ratio
    val toolSchemaReserveTokens = c.schema
    var msgs = input
`;
const report = String.raw`
    val policy = ContextWindowPolicy
    val overhead = if (compactionEnabled)
        policy.estimateTokens(systemPrompt) + policy.estimateTokens(compactedContext.summaryLayer) + recallTokens
        else null
    val raw = if (compactionEnabled) policy.computeKeepFromIndex(input,c.budget,overhead!!,c.keep ?: 0,
        c.reserve,c.ratio,c.schema) else 0
    check(policy.projectForUsage(input,compactionEnabled) == msgs)
    val changed = input.indices.count { input[it] !== msgs[it] }
    return listOf(computedKeepFromIndex,raw,changed,msgs.sumOf { policy.rowCost(it) }).joinToString(":")
}
fun main() {
`;
const main = String.raw`
    val configs = listOf(
        Config(1,enabled=false,prompt="A",summary="B",blocks=listOf("a","b")),
        Config(1),Config(200),Config(500),Config(820),Config(1150),Config(1400),Config(1600),
        Config(1800),Config(1950),Config(2150),
        Config(17500,ratio=90,schema=6700,reserve=null,prompt="x".repeat(150),summary="层",blocks=listOf("a","b")),
        Config(2000,ratio=85,keep=300,reserve=200,prompt="问答",summary="摘要",blocks=listOf("one","","two")),
        Config(128000,ratio=110,keep=1,reserve=-20,blocks=listOf("","  ","\n")),
        Config(1,ratio=-1,keep=-1,reserve=Int.MIN_VALUE,schema=0),
        Config(11000,ratio=30,keep=0,schema=6700,prompt="abc",summary="😀",blocks=listOf("一","二","三"))
    )
    for ((i,c) in configs.withIndex()) {
        val recall = policy.estimateTokens(c.blocks.joinToString("\n"))
        val overhead = if (c.enabled) policy.estimateTokens(c.prompt)+policy.estimateTokens(c.summary)+recall else null
        println(listOf("config",i,value(listOf(c.budget,c.enabled,c.ratio,c.schema,c.keep,c.reserve,c.prompt,c.summary,c.blocks)),
            recall,overhead).joinToString("\t"))
    }
    val histories = linkedSetOf<List<Int>>(emptyList(),listOf(1),listOf(2,4),listOf(0,2,4,0),
        listOf(2,3,4,6,5,3,4,0,1),listOf(6,10,9,0,17,18,19,20),listOf(0,2,15,0,3,4,5,9,10,7))
    val groups = listOf(
        listOf(0,16), listOf(2,4,13,15,0,16), listOf(0,6,4,12,10,15,16),
        listOf(6,4,3,9,0,2,16), listOf(8,9,16,7,1,0,6,10),
        listOf(0,3,4,5,0,2,0,6,10,11,12,13,14,15,16)
    )
    val active = listOf(3,4,5,9,10)
    for (rows in groups) for (older in 0..7) for (count in 0..5) {
        histories.add(rows + (18 until 18+older) + listOf(0) + active.take(count))
    }
    for ((i,ids) in histories.withIndex()) {
        val input = ids.map { sample[it] }
        val columns = configs.map { evaluate(it,input) }
        println((listOf("history",i,ids.joinToString(",").ifEmpty { "-" })+columns).joinToString("\t"))
    }
}
`;
const source = [boundary.prefix, stale.details, 'object ContextWindowPolicy {', boundary.code,
  stale.code, 'fun rowCost(m:HarnessMessage) = tokensOf(m)', '}', setup,
  lines(assembler,139,139), lines(assembler,152,154), lines(assembler,159,173),
  report, staleSample, main].join('\n');
const output = kotlin(lib, source);
assert.equal(output.split('\n').filter(s=>s.startsWith('config\t')).length,16);
assert.equal(output.split('\n').filter(s=>s.startsWith('history\t')).length,295);
process.stdout.write(output);
