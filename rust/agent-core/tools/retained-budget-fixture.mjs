import assert from 'node:assert/strict';
import { lines,pinned,kotlin } from './kotlin-offline.mjs';
import { boundarySource } from './boundary-source.mjs';
import { staleSource } from './stale-source.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib && process.argv.length===4,
  'usage: node tools/retained-budget-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const a=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const {prefix,policy,code}=boundarySource(root);
const stale=staleSource(root);
assert(lines(a,219,219).includes('ImagePayloadCompressor.downscaleHarness('));
const limit=lines(a,207,215).trimEnd();
assert(limit.endsWith('),'));
assert(lines(policy,694,694).includes('message.imageUrls.size'));

// A178–192 is replaced by an observed in-memory snapshot, not a call.
// The new recall map is deliberately unlike the first. A212 still uses
// A139's original joined-value estimate. Never compile the image path.
const before=String.raw`
data class Profile(val budget:Int,val enabled:Boolean=true,val ratio:Int=100,val native:Boolean=false,
    val pure:Boolean=false,val keep:Int?=null,val reserve:Int?=0)
data class ModelFields(val compactionKeepRecentTokens:Int?,val compactionReserveTokens:Int?)
data class Snapshot(val messages:List<HarnessMessage>,val summaryLayer:String,val recallBlocks:Map<String,String>)
fun evaluate(p:Profile,input:List<HarnessMessage>,returned:Snapshot):String{
    val policy=ContextWindowPolicy
    val model=ModelFields(p.keep,p.reserve)
    val rawSystemPrompt=if(p.pure)"" else "x".repeat(1283)
    val first=Snapshot(input,"s".repeat(50),linkedMapOf("p" to "a","u" to "b"))
    var compactedContext=first
    var msgs=input
    val budgetTokens=p.budget
    val compactionEnabled=p.enabled
    val foldingRatioPercent=p.ratio
    val toolSchemaReserveTokens=policy.toolSchemaReserveTokensFor(
        pureChat=p.pure,toolDisabled=p.pure||!p.native)
`;
const middle=String.raw`
    val projected=msgs
    val raw=compactedContext.messages
    val stale=raw.indices.count{raw[it]!==projected[it]}
    val header=listOf(computedKeepFromIndex,raw.size,stale,recallTokens).joinToString(":")
`;
const after=String.raw`
    if(!compactionEnabled){
        check(msgs===projected)
        return header+":off"
    }
    val fitted=policy.estimateTokens(systemPrompt)
    val summary=policy.estimateTokens(compactedContext.summaryLayer)
    if(computedKeepFromIndex>0){
        check(compactedContext===returned)
        check(summary==policy.estimateTokens(returned.summaryLayer))
        check(policy.estimateTokens(returned.recallBlocks.values.joinToString("\n"))!=recallTokens)
    }else check(compactedContext===first)
    var changed=0
    var shortened=0
    var omitted=0
    for(i in msgs.indices){
        val start=projected[i]
        val end=msgs[i]
        if(start===end)continue
        check(start is UserMessage && end is UserMessage)
        changed++
        val lost=start.imageUrls!=end.imageUrls
        if(lost){
            check(end.imageUrls.isEmpty() && end.text.endsWith(notice(start)))
            omitted++
        }
        val body=if(lost)end.text.removeSuffix(notice(start))else end.text
        if(body!=start.text)shortened++
    }
    return header+":"+listOf(fitted,summary,fitted+summary+recallTokens,budgetLine,changed,shortened,omitted).joinToString(":")
}
fun main(){
    check(Runtime.version().feature()==21)
    val profiles=listOf(
        Profile(1,enabled=false),Profile(1),Profile(854),Profile(1600),Profile(3200,ratio=85,keep=300,reserve=200),
        Profile(11000,native=true),Profile(17500,native=true,pure=true,reserve=null),
        Profile(2000,reserve=Int.MIN_VALUE),Profile(128000,ratio=110,reserve=-20)
    )
    fun user(n:Int,images:Int=0)=UserMessage("u",1,"x".repeat(n),List(images){""})
    val sample=listOf<HarnessMessage>(user(1),user(6000),user(7000,2),user(0,2),user(5000),
        AssistantText("a",2,"z".repeat(10)),ToolResult("r",3,"none",true,"y".repeat(6000)),
        ToolResult("s",4,"none",true,"y"),user(12000),user(5003))
    val histories=listOf(listOf(2),listOf(0,5,0),listOf(0,6,1,7,7,7,7),
        listOf(8,5,2),listOf(3,5,9))
    val windows=listOf(null,emptyList(),listOf(8),listOf(3),listOf(2),
        listOf(0,6,1,7,7,7,7),listOf(1,5,2,8,3))
    val lengths=listOf(0,2000,10000)
    for((i,p) in profiles.withIndex())println(listOf("profile",i,p.budget,p.enabled,p.ratio,p.native,p.pure,p.keep,p.reserve).joinToString("\t"))
    for((i,h) in histories.withIndex())println(listOf("initial",i,h.joinToString(",")).joinToString("\t"))
    for((i,w) in windows.withIndex())println(listOf("window",i,w?.joinToString(",")?.ifEmpty{"-"}?:"same").joinToString("\t"))
    println("summaries\t"+lengths.joinToString(","))
    var total=0
    for((i,p) in profiles.withIndex())for((j,h) in histories.withIndex()){
        val source=h.map{sample[it]}
        for((k,w) in windows.withIndex()){
            val observed=w?.map{sample[it]}?:source
            val results=lengths.map{n->
                evaluate(p,source,Snapshot(observed,"s".repeat(n),mapOf("u" to "z".repeat(1200))))
            }
            println((listOf("result",i,j,k)+results).joinToString("\t"))
            total+=results.size
        }
    }
    println("total\t$total")
}
`;
const compiled=[prefix,stale.details,'object ContextWindowPolicy {',code,stale.code,
  lines(policy,19,20),lines(policy,22,24),lines(policy,631,652),lines(policy,661,700),lines(policy,866,877),'}',
  'fun notice(message:UserMessage):String=',lines(policy,694,694).trim().replace(/,$/,''),
  before,lines(a,136,136),lines(a,139,139),lines(a,152,154),lines(a,159,174),'compactedContext=returned',
  lines(a,193,199),middle,lines(a,200,217),after.replace('    val fitted=', '    val budgetLine = '+limit.slice(0,-1)+'\n    val fitted=')].join('\n');
const output=kotlin(lib,compiled);
assert(output.endsWith('total\t945\n'));
process.stdout.write(output);
