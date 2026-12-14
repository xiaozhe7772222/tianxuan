import assert from 'node:assert/strict';
import { lines,pinned,kotlin } from './kotlin-offline.mjs';
import { boundarySource } from './boundary-source.mjs';
import { staleSource } from './stale-source.mjs';
import { staleSample } from './stale-sample.mjs';

const [root,lib]=process.argv.slice(2);
assert(root && lib && process.argv.length===4,
  'usage: node tools/observed-window-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const a=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const client=pinned(root,'ProviderClient','7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
const boundary=boundarySource(root);
const stale=staleSource(root);
assert(lines(a,193,193).includes('msgs = compactedContext.messages'));
assert(lines(a,200,200).includes('if (compactionEnabled)'));

// Local records only. The object receiving A178 is a probe, never the real
// compaction manager. It can return its input, supply literal synthetic rows,
// or throw. No stores, locks, sessions, provider clients or task dispatch.
const before=String.raw`
data class Profile(val budget:Int,val enabled:Boolean=true,val mode:ToolCallMode=ToolCallMode.DISABLED,
    val pure:Boolean=false,val vision:Boolean=true,val keep:Int?=null)
data class ModelFields(val compactionKeepRecentTokens:Int?,val compactionReserveTokens:Int?,val visionEnabled:Boolean)
data class Snapshot(val messages:List<HarnessMessage>,val summaryLayer:String,val recallBlocks:Map<String,String>)
data class SummaryRequestContext(val systemPrompt:String,val summaryLayer:String,val toolCallMode:ToolCallMode,
    val visionEnabled:Boolean,val recallBlocks:Map<String,String>,val replayPrefix:List<HarnessMessage>)
data class Observation(val key:String, val before:Snapshot,val cut:Int,val model:ModelFields,
    val fields:SummaryRequestContext)
class Escaped:RuntimeException()
class Probe(val code:Char,val rows:List<HarnessMessage>){
    var observed:Observation?=null
    fun compact(key:String,before:Snapshot,cut:Int,model:ModelFields,summaryContext:SummaryRequestContext):Snapshot{
        check(observed==null)
        observed=Observation(key,before,cut,model,summaryContext)
        return when(code){
            'S'->before
            'R'->Snapshot(rows,"new",emptyMap())
            'F'->throw Escaped()
            'C'->throw java.util.concurrent.CancellationException()
            else->error("bad synthetic observation")
        }
    }
}
fun evaluate(p:Profile,original:List<HarnessMessage>,code:Char,rows:List<HarnessMessage>):String{
    val rawSystemPrompt=if(p.pure)"" else "x".repeat(1283)
    val first=Snapshot(original,"z",linkedMapOf("p" to "a","u" to "b"))
    var compactedContext=first
    val compactionManager=Probe(code,rows)
    val compactionEnabled=p.enabled
    val sessId="s"
    val model=ModelFields(p.keep,0,p.vision)
    val budgetTokens=p.budget
    val foldingRatioPercent=100
    val toolCallMode=if(p.pure)ToolCallMode.DISABLED else p.mode
    val toolSchemaReserveTokens=ContextWindowPolicy.toolSchemaReserveTokensFor(
        pureChat=p.pure,toolDisabled=toolCallMode==ToolCallMode.DISABLED)
    var msgs=original
`;
const start=String.raw`
    val prior=msgs
    val thrown=try{
`;
const after=String.raw`
        '-'
    }catch(_:Escaped){'F'}catch(_:java.util.concurrent.CancellationException){'C'}
    val record=compactionManager.observed
    val initialChanges=original.indices.count{original[it]!==prior[it]}
    if(record==null){
        check(computedKeepFromIndex==0 && thrown=='-' && msgs===prior)
    }else{
        check(computedKeepFromIndex>0 && record.cut==computedKeepFromIndex)
        check(record.key=="s" && record.before===first && record.model===model)
        val fields=record.fields
        check(fields.systemPrompt==systemPrompt && fields.summaryLayer==first.summaryLayer)
        check(fields.toolCallMode==toolCallMode && fields.visionEnabled==model.visionEnabled)
        check(fields.recallBlocks===first.recallBlocks && fields.replayPrefix==prior.take(record.cut))
        if(thrown=='-')check(compactedContext.messages==if(code=='S')original else rows)
    }
    val tag=when{
        thrown!='-'->thrown
        record==null->'I'
        else->'R'
    }
    val changes=if(thrown=='-')msgs.indices.count{msgs[it]!==compactedContext.messages[it]} else -1
    val size=if(thrown=='-')msgs.size else -1
    val prefix=record?.fields?.replayPrefix?.size ?: -1
    return listOf(tag,computedKeepFromIndex,initialChanges,prefix,size,changes).joinToString(":")
}
fun main(){
    check(Runtime.version().feature()==21)
`;
const main=String.raw`
    val profiles=listOf(Profile(1),Profile(1,enabled=false),Profile(854),Profile(855),
        Profile(1700),Profile(1700,mode=ToolCallMode.NATIVE,vision=false),
        Profile(17500,mode=ToolCallMode.JSON_TEXT,keep=1),
        Profile(1400,mode=ToolCallMode.NATIVE,pure=true),
        Profile(1,mode=ToolCallMode.JSON_TEXT,keep=1,vision=false))
    val inputs=listOf(listOf(0),listOf(0,1,0),listOf(0,2,4,0),
        listOf(0,6,12,18,19,20,21,0),listOf(0,2,12,18,19,20,21,0),
        listOf(0,2,4,13,15,0,16,18,19,20,21,22,23,24,0),
        listOf(0,3,4,5,0,2,0,6,10,11,12,13,14,15,16),
        listOf(0,2,3,4,5,9,10,16,17,18,19,20,0,1))
    val replies=listOf('S' to emptyList(),'R' to emptyList(),'R' to listOf(0),
        'R' to listOf(6,12,18,19,20,21),
        'R' to listOf(0,2,12,18,19,20,21,0),
        'R' to listOf(0,6,12,18,19,20,21,0),
        'R' to listOf(0,6,12,18,19,20,21,0,12),
        'R' to listOf(0,2,4,13,15,0,16,18,19,20,21,22,23,24,0,1),
        'F' to emptyList(),'C' to emptyList())
    for((i,p) in profiles.withIndex()) println(listOf("profile",i,p.budget,p.enabled,p.mode,
        p.pure,p.vision,p.keep).joinToString("\t"))
    for((i,h) in inputs.withIndex()) println(listOf("history",i,h.joinToString(",")).joinToString("\t"))
    for((i,r) in replies.withIndex()) println(listOf("reply",i,r.first,r.second.joinToString(",").ifEmpty{"-"}).joinToString("\t"))
    val all=StringBuilder()
    for ((i,p) in profiles.withIndex())for((j,h) in inputs.withIndex()){
        val source=h.map{sample[it]}
        val values=replies.map{(code,ids)->evaluate(p,source,code,ids.map{sample[it]})}
        values.forEach{all.append(it[0])}
        println((listOf("result",i,j)+values).joinToString("\t"))
    }
    val counts="IRFC".map{c->all.count{it==c}}
    println(listOf("total",all.length,"IRFC",counts.joinToString(",")).joinToString("\t"))
}
`;
const source=[boundary.prefix,lines(client,661,661),stale.details,'object ContextWindowPolicy {',boundary.code,
  stale.code,lines(boundary.policy,19,20),lines(boundary.policy,631,652),'}',
  before,lines(a,136,136),lines(a,139,139),lines(a,152,154),lines(a,159,173),start,
  lines(a,174,199),after,staleSample,main].join('\n');
const output=kotlin(lib,source);
assert(output.includes('total\t720\tIRFC\t'));
process.stdout.write(output);
