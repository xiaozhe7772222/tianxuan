import assert from 'node:assert/strict';
import { lines,pinned,kotlin } from './kotlin-offline.mjs';
import { boundarySource } from './boundary-source.mjs';
import { staleSource } from './stale-source.mjs';
import { staleSample } from './stale-sample.mjs';
import { units } from './compact-source.mjs';

const [root,lib]=process.argv.slice(2);
assert(root && lib && process.argv.length===4,
  'usage: node tools/fold-preview-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const a=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const boundary=boundarySource(root);
const stale=staleSource(root);
assert(lines(a,174,174).includes('if (computedKeepFromIndex > 0)'));

// Only the local input accounting statements and pure helpers. Skip the
// provider message at A141–144 and never enter compaction at A174.
const before=String.raw`
data class ModelFields(val compactionKeepRecentTokens:Int?, val compactionReserveTokens:Int?)
data class LayerFields(val summaryLayer:String,val recallBlocks:Map<Int,String>)
data class Profile(val budget:Int,val enabled:Boolean=true,val ratio:Int=100,
    val native:Boolean=false,val keep:Int?=null,val reserve:Int?=0)
data class Shape(val pure:Boolean,val raw:String,val summary:String,val blocks:List<String>)
fun evaluate(c:Profile,s:Shape,input:List<HarnessMessage>):String {
    val rawSystemPrompt=s.raw
    val compactedContext=LayerFields(s.summary,s.blocks.withIndex().associate { it.index to it.value })
    val compactionEnabled=c.enabled
    val model=ModelFields(c.keep,c.reserve)
    val budgetTokens=c.budget
    val foldingRatioPercent=c.ratio
    val toolSchemaReserveTokens=ContextWindowPolicy.toolSchemaReserveTokensFor(
        pureChat=s.pure, toolDisabled=s.pure || !c.native)
    var msgs=input
`;
const report=String.raw`
    val tag=when{
        rawSystemPrompt.isBlank()->"B"
        rawSystemPrompt===systemPrompt->"F"
        else->"C"
    }
    val policy=ContextWindowPolicy
    val total=if(compactionEnabled)
        policy.estimateTokens(systemPrompt)+policy.estimateTokens(compactedContext.summaryLayer)+recallTokens
        else null
    val changes=input.indices.count{input[it]!==msgs[it]}
    return listOf(tag,systemPrompt.length,recallTokens,total,changes,computedKeepFromIndex,
        toolSchemaReserveTokens).joinToString(":")
}
fun main(){
    check(Runtime.version().feature()==21)
`;
const main=String.raw`
    val profiles=listOf(
        Profile(1,enabled=false),Profile(1),Profile(853),Profile(854),Profile(855),
        Profile(1400,ratio=85,keep=300,reserve=200),Profile(1700),
        Profile(17500,ratio=90,native=true,reserve=null),
        Profile(128000,ratio=110,native=true,keep=1,reserve=-20),
        Profile(1,ratio=-1,keep=-1,reserve=Int.MIN_VALUE),
        Profile(500,enabled=false,native=true),
        Profile(11000,ratio=30,native=true,keep=0)
    )
    val layers=listOf(
        Shape(false,"","",emptyList()),
        Shape(true,"","s",listOf("")),
        Shape(true,"","zz",listOf("a","b")),
        Shape(false,"\u001c \u3000","",listOf(""," ")),
        Shape(false,"x".repeat(1282),"s",listOf("one","","two")),
        Shape(false,"x".repeat(1283),"s",emptyList()),
        Shape(false,"甲".repeat(1751),"文".repeat(50),listOf("a","","b")),
        Shape(false,"q😀".repeat(725).take(2048),"文😀".repeat(10).take(14),listOf("a","b")),
        Shape(false,"💭".repeat(4096),"s",listOf("\u0085","界")),
        Shape(false,"z".repeat(10000),"x".repeat(1000),listOf("","z"))
    )
    val histories=listOf(
        listOf(0), listOf(0,1,0), listOf(0,2,4,0),
        listOf(6,10,9,0,17,18,19,20),listOf(0,2,15,0,3,4,5,9,10,7),
        listOf(0,2,4,13,15,0,16,18,19,20,21,22,23,24,0),
        listOf(0,3,4,5,0,2,0,6,10,11,12,13,14,15,16),
        listOf(0,2,3,4,5,9,10,16,17,18,19,20,0,1)
    )
    for((i,p) in profiles.withIndex())println(listOf("profile",i,p.budget,p.enabled,p.ratio,
        p.native,p.keep,p.reserve).joinToString("\t"))
    for((i,s) in layers.withIndex()){
        val digest=java.security.MessageDigest.getInstance("SHA-256")
        for(text in listOf(s.raw,s.summary)+s.blocks)digest.mix(text)
        println(listOf("layer",i,s.pure,s.blocks.size,digest.digest().hex()).joinToString("\t"))
    }
    for((i,h) in histories.withIndex())println(listOf("history",i,h.joinToString(",")).joinToString("\t"))
    var count=0
    for((i,p) in profiles.withIndex())for((j,s) in layers.withIndex()){
        val cols=histories.map{h->evaluate(p,s,h.map{sample[it]})}
        println((listOf("result",i,j)+cols).joinToString("\t"))
        count+=cols.size
    }
    println("total\t$count")
}
`;
const source=[boundary.prefix,units,stale.details,'object ContextWindowPolicy {',boundary.code,stale.code,
  lines(boundary.policy,19,20),lines(boundary.policy,631,652),'}',before,
  lines(a,136,136),lines(a,139,139),lines(a,152,154),lines(a,159,173),
  report,staleSample,main].join('\n');
const output=kotlin(lib,source);
assert(output.endsWith('total\t960\n'));
process.stdout.write(output);
