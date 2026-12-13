import assert from 'node:assert/strict';
import { kotlin, lines, pinned } from './kotlin-offline.mjs';
import { byteSource } from './byte-source.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib && process.argv.length===4,
  'usage: node tools/session-payload-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const a=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const img=pinned(root,'ImagePayloadCompressor','6c331fcc77bf516b3b4f08b364b1ce0d194064b0');
const {prefix,policy,body}=byteSource(root);
assert.equal(lines(a,220,220).trim(),'msgs = ContextWindowPolicy.enforceRequestByteBudget(msgs, toolCallDetailsOf(msgs))');

// No Android implementation compiled. Never invoke a tool or use a
// result pointer. Absent/failed observations are Rust-only checks.
const setup=String.raw`
data class Snapshot(val messages:List<HarnessMessage>,val summaryLayer:String,
    val recallBlocks:Map<String,String> = mapOf("u" to ""))
object Model{
    val compactionKeepRecentTokens:Int?=null
    val compactionReserveTokens:Int?=0
}
fun row(tag:String):HarnessMessage {
    val cap=ContextWindowPolicy.REQUEST_BODY_HARD_LIMIT_BYTES
    fun user(s:String)=UserMessage("u",1,s)
    fun result(size:Int,id:String="r")=ToolResult(id,2,"c",true,"y".repeat(size))
    return when(tag){
        "u"->user("x")
        "lead"->user("x".repeat(2200))
        "giant"->user("x".repeat(7000))
        "split"->user("x"+"😀".repeat(3500))
        "pad"->user("p".repeat(cap-64))
        "high"->user("p".repeat(cap-63))
        "old"->result(9000,"old")
        "recent"->result(1,"short")
        "under"->result(cap-130)
        "equal"->result(cap-129)
        "over"->result(cap-128)
        "edge"->result(7500)
        "stuck"->result(7501)
        "again"->result(9000)
        "near"->result(cap-4500)
        "bulk"->result(cap)
        "short","longer","initial-detail"->ToolCall("c",3,HarnessTool.READ,buildJsonObject{},rawToolName=tag)
        "esc"->AssistantText("a",4,"\"\\\n中",reasoning="\u0001")
        else->error("unknown fixture tag")
    }
}
fun probe(label:String, mode:String, names:String, summary:Int=0){
    val selected=if(names=="-")emptyList()else names.split(",").map(::row)
    val input=if(mode=="return")listOf(row("lead"),row("initial-detail"),row("u"))else selected
    val returned=Snapshot(selected,"s".repeat(summary))
    var compactedContext=Snapshot(input,"")
    var msgs=input
    val model=Model
    val p=ContextWindowPolicy
    val budgetTokens=854
    val compactionEnabled=mode!="off"
    val foldingRatioPercent=100
    val toolSchemaReserveTokens=0
    val rawSystemPrompt=""
`;
const prior=String.raw`
    check((computedKeepFromIndex>0)==(mode=="return"))
    val raw=compactedContext.messages
    check(raw===selected)
    val staleRows=raw.indices.count{raw[it]!==msgs[it]}
    val projected=msgs
`;
const before=String.raw`
    val giantRows=projected.indices.count{projected[it]!==msgs[it]}
    val prepared=msgs
`;
const after=String.raw`
    check(prepared.size==msgs.size)
    val edits=msgs.indices.count{i->
        val old=prepared[i]
        val next=msgs[i]
        if(old!==next)check(old is ToolResult && next is ToolResult && old.copy(output=next.output)==next)
        old!==next
    }
    check((edits==0)==(msgs===prepared))
    fun size(items:List<HarnessMessage>)=if(items.isEmpty())"-" else p.estimateHarnessPayloadBytes(items).toString()
    if(label=="protected"){
        check(p.estimateHarnessPayloadBytes(raw)>p.REQUEST_BODY_HARD_LIMIT_BYTES)
        check(p.estimateHarnessPayloadBytes(prepared)<=p.REQUEST_BODY_HARD_LIMIT_BYTES)
        check(staleRows==1 && giantRows==1 && edits==0)
    }
    println(listOf(label,mode,names,summary,computedKeepFromIndex,raw.size,staleRows,giantRows,
        size(raw),size(prepared),size(msgs),edits).joinToString("\t"))
}
fun main(){
    check(Runtime.version().feature()==21)
    println("limit\t"+ContextWindowPolicy.REQUEST_BODY_HARD_LIMIT_BYTES)
    probe("empty","return","-")
    probe("direct","initial","u,esc")
    probe("split-unit","initial","split")
    probe("stale","return","u,old,u,recent,recent,recent,recent")
    probe("both","return","u,old,giant,recent,recent,recent,recent")
    probe("summary","return","u,old,giant,recent,recent,recent,recent",3000)
    probe("protected","return","u,old,giant,recent,recent,recent,near")
    probe("active","return","u,old,giant,recent,recent,recent,bulk")
    probe("last-short","return","longer,bulk,short")
    probe("last-longer","return","short,bulk,longer")
    probe("under","off","u,under")
    probe("equal","off","u,equal")
    probe("over","off","u,over")
    probe("no-candidate","off","high")
    probe("edge","off","pad,edge")
    probe("stuck","off","pad,stuck")
    probe("again","off","pad,again")
}
`;
const source=[
  prefix,lines(a,250,253),
  lines(img,15,15),lines(img,21,31),'private fun downscaleDataUrl(url:String):String=error("unexpected image visit")','}',
  'object ContextWindowPolicy {',body,lines(policy,19,20),lines(policy,631,652),
  lines(policy,707,751),lines(policy,832,855),'}',
  setup,lines(a,136,136),lines(a,139,139),lines(a,152,154),lines(a,159,174),
  'compactedContext=returned',lines(a,193,199),prior,lines(a,200,217),before,
  lines(a,219,219),'check(msgs===prepared)',lines(a,220,220),after,
].join('\n');
const output=kotlin(lib,source);
assert.equal(output.trimEnd().split('\n').length,18);
process.stdout.write(output);
