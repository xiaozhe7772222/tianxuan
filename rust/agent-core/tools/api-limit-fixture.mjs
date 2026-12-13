import assert from 'node:assert/strict';
import { lines,kotlin,pinned } from './kotlin-offline.mjs';
import { units } from './compact-source.mjs';
import { byteSource } from './byte-source.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib,'usage: node tools/api-limit-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const {prefix,body,policy}=byteSource(root);
// Check placement without running either assembler or exposing prompt content.
const assembler=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const replay=pinned(root,'compaction/CompactionSummarizer','32e72e3f4f92cb122ae52971931b946af98ba2d2');
assert(lines(assembler,141,144).includes('content = systemPrompt'));
assert(lines(assembler,221,229).includes('content = summaryLayer'));
assert(lines(assembler,239,241).includes('SPLIT_TURN_BRIDGE_MESSAGE'));
assert(lines(assembler,242,246).includes('downscale(projectedMessages)'));
assert(lines(replay,246,255).includes('ContextWindowPolicy.shrinkApiMessagesToByteBudget('));
assert(lines(replay,257,266).includes('addAll(converted)'));
const main=String.raw`
fun main(){
    val p=ContextWindowPolicy
    data class Spec(val role:String,val text:String?=null,val n:Int=1,val imgs:List<Int> = emptyList(),
        val reasoning:Int=0,val arguments:Int=0,val wrap:Boolean=false)
    val spec=listOf(
        Spec("system","S",10000),Spec("System","S",10000),Spec("system ","S",10000),
        Spec("user","x",7500),Spec("tool","x",7501),Spec("assistant","x",7580),
        Spec("user","x",7581),Spec("user","a",9000),Spec("tool","b",9000),
        Spec("other","中",8800),Spec("assistant","😀",4999,wrap=true),
        Spec("system",null,imgs=listOf(11000)),Spec("user","hello",imgs=listOf(12000,7000)),
        Spec("tool","out",imgs=listOf(2)),Spec("assistant","q\n",7000,listOf(12000),100,160),
        Spec("assistant",null,reasoning=20000,arguments=8000),
        Spec("assistant","",arguments=15000),Spec("tool","x",11),
        Spec("system","中",9000,listOf(8000)),Spec("user",null,imgs=listOf(1)),
        Spec("user","a",14000,listOf(5000,9000)),Spec("","z",11000)
    )
    val sample=spec.mapIndexed { i,c ->
        println(listOf("sample",i,value(listOf(c.role,c.text,c.n,c.imgs,c.reasoning,c.arguments,c.wrap))).joinToString("\t"))
        val text=c.text?.repeat(c.n)
        ApiMessage(role=c.role,content=if (c.wrap) "a"+text+"b" else text,
            reasoning_content=if(c.reasoning>0) "r".repeat(c.reasoning) else null,
            tool_calls=if(c.arguments>0) listOf(ApiToolCall("id","opaque",ApiFunctionCall("label","q".repeat(c.arguments)))) else null,
            tool_call_id="row-$i",imageUrls=c.imgs.map { n -> "x".repeat(n) })
    }
    val histories=listOf(
        listOf(),listOf(0),listOf(1),listOf(2),listOf(3),listOf(4),listOf(5),listOf(6),
        listOf(7,8),listOf(8,7),listOf(7,9),listOf(10),listOf(11),listOf(12,11,13),
        listOf(13),listOf(14),listOf(15),listOf(16),listOf(17),listOf(18),listOf(19),
        listOf(20),listOf(21),listOf(0,7,9,10,12,14,15),listOf(11,12,18,20),
        listOf(1,6,4,5,0),listOf(13,9,11,14,12),listOf(0,1,2,7,8,9,10,11,12,13,14,15,16,18,20)
    )
    for ((i,ids) in histories.withIndex()){
        val input=ids.map{sample[it]}
        val before=p.estimateApiPayloadBytes(input)
        for(limit in listOf(-1,0,1,7500,7580,8000,12000,16000,17200,21000,32000,4194304,before,before-1).distinct()){
            val output=p.shrinkApiMessagesToByteBudget(input,limit)
            check(input.size==output.size)
            val changes=mutableListOf<String>()
            val digest=java.security.MessageDigest.getInstance("SHA-256")
            for (index in input.indices){
                val a=input[index]
                val b=output[index]
                if(a===b) continue
                check(a.copy(content=b.content,imageUrls=b.imageUrls)==b)
                check(b.imageUrls.isEmpty() || b.imageUrls==a.imageUrls)
                changes.add(listOf(index,b.content!!.length,b.imageUrls.size).joinToString(":"))
                digest.mix(b.content!!)
            }
            println(listOf("row",i,ids.joinToString(",").ifEmpty { "-" },limit,before,input===output,
                changes.joinToString(",").ifEmpty { "-" },p.estimateApiPayloadBytes(output),digest.digest().hex()).joinToString("\t"))
        }
    }
}
`;
const source=[prefix,units,'object ContextWindowPolicy {',body,lines(policy,754,796),lines(policy,848,855),'}',main].join('\n');
const output=kotlin(lib,source);
assert.equal(output.split('\n').filter(s=>s.startsWith('sample\t')).length,22);
process.stdout.write(output);
