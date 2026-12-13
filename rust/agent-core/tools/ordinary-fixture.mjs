import assert from 'node:assert/strict';
import { kotlin,lines,pinned,pinnedAt } from './kotlin-offline.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib && process.argv.length===4,
  'usage: node tools/ordinary-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const a=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const mode=pinnedAt(root,'core/model/src/main/java/top/wkbin/tianxuan/core/model/RunMode.kt',
  '22b5a7da1ee6b3498cd928c2967cc5853727868e');
const entity=pinnedAt(root,'core/database/src/main/java/top/wkbin/tianxuan/core/database/AgentApprovalEntity.kt',
  '124eb89f64f425d7cb023fb44e5eb1faba059ee7');
assert(lines(a,56,56).includes('sessionRunMode: String? = null'));
assert(lines(a,123,123).includes('systemPromptBuilder.build('));
assert(lines(entity,51,51).includes('val runMode: String = RunMode.BUILD.id'));
assert(lines(entity,100,100).includes('suspend fun getSettings(): AgentApprovalSettingsEntity?'));

// A118–122 and RunMode.fromId call the original one-line currentRunMode
// on a local value-only double. The builder at A123 is never compiled.
// No Room, Android, repository implementation or coroutine scheduler.
const before=String.raw`
val ids=listOf(null,"plan","build",""," ","Plan","PLAN","BUILD"," plan","plan ",
    "plan\n","plan\u0000","p\u200blan","ＰＬＡＮ","计划","other")
data class Model(val pureChatMode:Boolean)
data class Setting(val runMode:String)
class Read(val index:Int){
    var calls=0
    suspend fun getSettings():Setting?{
        calls++
        return when(index){
            ids.size->throw IllegalStateException()
            ids.size+1->throw java.util.concurrent.CancellationException()
            else->ids[index]?.let(::Setting)
        }
    }
}
class Probe(val dao:Read){
`;
const middle=String.raw`
}
suspend fun observe(model:Model,sessionRunMode:String?,agentApprovalRepository:Probe):Char{
`;
const after=String.raw`
    return when(rawSystemPrompt){
        "PLAN" -> 'P'
        "BUILD" -> 'B'
        "" -> '-'
        else -> error("unexpected mode")
    }
}
fun hash(s:String)=java.util.HexFormat.of().formatHex(
    java.security.MessageDigest.getInstance("SHA-256").digest(s.toByteArray(Charsets.UTF_8)))
suspend fun main(){
    check(Runtime.version().feature()==21)
    println("ids\t"+ids.joinToString(","){it?.let(::hash)?:"-"})
    println("extras\tfailed,cancelled")
    var cases=0
    var reads=0
    for(pure in listOf(false,true))for((i,id)in ids.withIndex()){
        val calls=StringBuilder()
        val output=StringBuilder()
        for(j in 0 until ids.size+2){
            val read=Read(j)
            val result=observe(Model(pure),id,Probe(read))
            check(read.calls in 0..1)
            calls.append(read.calls)
            output.append(result)
            cases++
            reads+=read.calls
        }
        println(listOf("group",pure,i,calls,output).joinToString("\t"))
    }
    println("totals\t$cases\t$reads")
}
`;
const source=[lines(mode,12,20),before,lines(entity,143,143),middle,lines(a,118,122),
  '            runMode.name',lines(a,133,135),after].join('\n');
const output=kotlin(lib,source);
assert(output.includes('totals\t576\t18'));
process.stdout.write(output);
