import assert from 'node:assert/strict';
import { kotlin,lines,pinned } from './kotlin-offline.mjs';
import { domain } from './message-source.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib && process.argv.length===4,
  'usage: node tools/recall-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const {src}=domain(root);
const a=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const compacted=pinned(root,'compaction/CompactionModels','b8d3d9a73e1e2a42f8db48c9f753134180473f93');
// These three source files are anchors only. Never compile the store,
// selector, repository or compaction manager into this fixture.
const tree=pinned(root,'session/SessionTreeStore','61c65557f11e40f008e46f90356378a19055a9a5');
const selector=pinned(root,'prompt/MemoryRecallSelector','ddc51a8d84aa4a2a2cc17a522acd44193681d87b');
const manager=pinned(root,'compaction/CompactionManager','be2004441405ca5b6104a81a6d92158c1030958c');
assert(lines(tree,124,124).includes('if (block.isBlank()) return false'));
assert(lines(tree,125,126).includes('runCatching {'));
assert(lines(tree,137,140).includes('}.isSuccess'));
assert(lines(selector,64,71).includes('listOf(memory, plan).filter { it.isNotBlank() }'));
assert(lines(manager,301,308).includes('userMessageId to entry.payloadJson'));
assert(lines(a,107,107).includes('block.isNotBlank() && sessionStore.appendRecallBlock('));

// Synchronous in-memory doubles record only the stages actually reached.
// Assertions on passed arguments run OUTSIDE the original catch(Throwable).
const before=String.raw`
data class Mode(val pureChatMode:Boolean)
class SimulatedAppendFailure: RuntimeException()
val candidates=listOf("", " \t", "\u3000\u00a0", "\u001c", "\u0085", "\u200b", "x", " x\n")
val histories=listOf(
    listOf<HarnessMessage>(UserMessage("u",1,"ordinary")),
    listOf<HarnessMessage>(UserMessage("p",90,"@kb:"),UserMessage("u",1,"ordinary"),AssistantText("a",99,"@kb:")),
    listOf<HarnessMessage>(UserMessage("u",1,"@kb:"),UserMessage("u",1,"",listOf("")),AssistantText("a",1,"tail"))
)
val maps=listOf(
    emptyMap(),mapOf("p" to "old"),mapOf("U" to "other"),mapOf("u " to "other"),
    mapOf("u" to ""),mapOf("u" to "\t"),mapOf("u" to "old"),mapOf("p" to "old","u" to "old")
)
class Probe(
    val prior:Map<String,String>, val choice:Int, val reply:Int
):Map<String,String> by prior {
    val trace=StringBuilder()
    var owner:String?=null
    var checkedKey:String?=null
    var selectorSession:String?=null
    var selectedUserText:String?=null
    var appendedSession:String?=null
    var appendedKey:String?=null
    var candidate:String?=null
    override fun containsKey(key:String):Boolean{
        trace.append('M')
        checkedKey=key
        return prior.containsKey(key)
    }
    fun turnPrefixBlock(projectOwnerId:String,sessionId:String,userMessage:String):String{
        trace.append('S')
        owner=projectOwnerId
        selectorSession=sessionId
        selectedUserText=userMessage
        return when(choice){
            8->throw IllegalStateException()
            9->throw CancellationException()
            else->candidates[choice]
        }
    }
    fun appendRecallBlock(sessionId:String,userMessageId:String,block:String):Boolean{
        trace.append('A')
        appendedSession=sessionId
        appendedKey=userMessageId
        candidate=block
        return when(reply){
            0->false
            1->true
            2->throw SimulatedAppendFailure()
            3->throw CancellationException()
            else->error("invalid synthetic reply")
        }
    }
}
fun evaluate(pure:Boolean,h:Int,m:Int,s:Int,r:Int):Pair<Char,Char>{
    val model=Mode(pure)
    val msgs=histories[h]
    val probe=Probe(maps[m],s,r)
    val original=CompactedContext(messages=msgs,recallBlocks=probe,sourceMaxSequence=31)
    var compactedContext=original
    val memoryRecallSelector=probe
    val sessionStore=probe
    val workspacePath="\u00a0/w///\t"
    val sessId="s"
    val thrown=try{
`;
const after=String.raw`
        '-'
    }catch(_:CancellationException){'C'}catch(_:SimulatedAppendFailure){'F'}
    val trace=probe.trace.toString()
    check(trace in listOf("","M","MS","MSA"))
    if('M' in trace)check(probe.checkedKey=="u")
    if('S' in trace)check(probe.owner=="/w" && probe.selectorSession=="s" &&
        probe.selectedUserText==if(h==2)"" else "ordinary")
    if('A' in trace)check(probe.appendedSession=="s" && probe.appendedKey=="u" &&
        probe.candidate==candidates[s] && probe.candidate!!.isNotBlank())
    val copied=compactedContext!==original
    if(copied){
        check(trace=="MSA" && thrown=='-' && r==1)
        check(compactedContext==original.copy(recallBlocks=maps[m]+("u" to candidates[s])))
    }
    val outcome=when{
        thrown=='C'->if(trace=="MS")'C' else 'X'
        thrown=='F'->'F'
        copied->'T'
        trace=="MSA"->'N'
        trace=="MS"->if(s==8)'S' else 'B'
        trace=="M"->'E'
        else->'P'
    }
    return trace.length.digitToChar() to outcome
}
fun main(){
    check(Runtime.version().feature()==21)
    println("keys\t"+maps.joinToString(""){if(it.containsKey("u"))"1" else "0"})
    println("blocks\t"+candidates.joinToString(""){if(it.isBlank())"B" else "V"}+"FC")
    println("append\tNTFC")
    val all=StringBuilder()
    for(p in listOf(false,true))for(h in histories.indices)for(m in maps.indices){
        val seen=StringBuilder()
        val decision=StringBuilder()
        for(s in 0..9)for(r in 0..3){
            val (stage,outcome)=evaluate(p,h,m,s,r)
            seen.append(stage)
            decision.append(outcome)
        }
        println(listOf("group",p,h,m,seen,decision).joinToString("\t"))
        all.append(decision)
    }
    val order="PESBCNTFX"
    check(all.length==1920 && all.all{it in order})
    println(listOf("totals",all.length,order,order.map{c->all.count{it==c}}.joinToString(",")).joinToString("\t"))
}
`;
const source=['import java.util.concurrent.CancellationException',src,lines(compacted,59,86),
  before,lines(a,93,113),after].join('\n');
const output=kotlin(lib,source);
assert(output.includes('totals\t1920\tPESBCNTFX\t'));
process.stdout.write(output);
