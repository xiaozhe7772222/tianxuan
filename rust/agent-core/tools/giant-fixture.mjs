import assert from 'node:assert/strict';
import { lines, kotlin, pinned } from './kotlin-offline.mjs';
import { units } from './compact-source.mjs';
import { boundarySource } from './boundary-source.mjs';
import { staleSource } from './stale-source.mjs';
const [root,lib] = process.argv.slice(2);
assert(root && lib, 'usage: node tools/giant-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const { prefix,policy,tests,code } = boundarySource(root);
const stale=staleSource(root);
const assembler=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
assert(lines(assembler,200,217).includes('ContextWindowPolicy.truncateOversizedUserMessages('));
const original=lines(tests,105,133).replaceAll('@Test','');
const main=String.raw`
fun main() {
    val policy=ContextWindowPolicy
    val patterns=listOf("文档内容行。","x","😀"," \u3000\t","a😀中文","x\r\nq","á-?!","z")
    for ((i,pattern) in patterns.withIndex()) println(listOf("pattern",i,JsonPrimitive(pattern)).joinToString("\t"))
    // All inputs here have valid paired UTF-16. A clipped result need not.
    data class Input(val kind:String,val pattern:Int,val repeats:Int,val images:Int=0)
    val specs=listOf(
        Input("u",0,4000),Input("u",1,6),Input("a",1,6),
        Input("u",1,4999),Input("u",1,5000),Input("u",1,5003),
        Input("u",1,6000),Input("u",1,12000),Input("u",2,3450),
        Input("u",4,2800),Input("u",1,0,1),Input("u",1,100,2),
        Input("u",1,2000,1),Input("u",1,7000,2),Input("u",3,2000,2),
        Input("u",5,3000),Input("u",1,0),Input("a",1,14000),
        Input("u",7,6000),Input("r",1,1900),Input("r",1,600),
        Input("u",6,2400,1),Input("u",1,4003,1),Input("u",0,600,1)
    )
    val sample=specs.mapIndexed { i,c ->
        val text=patterns[c.pattern].repeat(c.repeats)
        val images=(0 until c.images).map { "fixture:$it" }
        val row:HarnessMessage=when(c.kind) {
            "u" -> UserMessage("m-$i",i.toLong(),text,images)
            "a" -> AssistantText("m-$i",i.toLong(),text)
            else -> ToolResult("m-$i",i.toLong(),"missing",false,text)
        }
        println(listOf("sample",i,c.kind,c.pattern,c.repeats,c.images,policy.cost(row)).joinToString("\t"))
        row
    }
    val targets=listOf(-1,0,1,12,24,25,30,45,55,65,100,800,803,8000,Int.MAX_VALUE)
    println("target\t"+targets.joinToString("\t"))
    for ((i,pattern) in patterns.withIndex()) for (n in listOf(0,14,59,145,650,1800)) {
        val digest=java.security.MessageDigest.getInstance("SHA-256")
        val input=pattern.repeat(n)
        val cells=targets.map { target ->
            val fitted=policy.fit(input,target)
            if (fitted==null) "-" else {
                digest.mix(fitted)
                fitted.length.toString()+":"+policy.estimateTokens(fitted)
            }
        }
        println((listOf("fit",i,n)+cells+digest.digest().hex()).joinToString("\t"))
    }
    val histories=listOf(
        listOf(),listOf(1,2,0),listOf(3),listOf(4),listOf(5),listOf(6,18),listOf(18,6),
        listOf(8),listOf(9),listOf(10),listOf(11,10),listOf(10,11),listOf(12),listOf(13),
        listOf(14),listOf(15),listOf(16),listOf(17),listOf(7,6,18),listOf(18,7,6),
        listOf(10,7,11,13,8),listOf(17,1,10),listOf(21,10,8,18),listOf(22,23,11),
        listOf(1,19,6,20,20,20,20),listOf(19,8,13,20,20,20,20),listOf(19,1,20,20,20,20)
    )
    for ((id,ids) in histories.withIndex()) {
        val input=ids.map { sample[it] }
        for (stale in if (19 in ids) listOf(false,true) else listOf(false)) {
            val projected=policy.projectForUsage(input,stale)
            val before=projected.sumOf { policy.cost(it) }
            val limits=listOf(-1,0,1,799,800,803,1600,2000,2399,2500,3300,4000,4800,6000,11000,100000,
                before,before-1).distinct()
            for (limit in limits) {
                val result=policy.truncateOversizedUserMessages(projected,limit)
                check(result.size==projected.size)
                val digest=java.security.MessageDigest.getInstance("SHA-256")
                val changes=mutableListOf<String>()
                for (i in projected.indices) {
                    val a=projected[i]
                    val b=result[i]
                    if (a===b) continue
                    check(a is UserMessage && b is UserMessage)
                    check(b.imageUrls.isEmpty() || a.imageUrls==b.imageUrls)
                    check(a.copy(text=b.text,imageUrls=b.imageUrls)==b)
                    digest.mix(b.text)
                    changes.add(listOf(i,b.text.length,b.imageUrls.size).joinToString(":"))
                }
                val total=result.sumOf { policy.cost(it) }
                println(listOf("row",id,ids.joinToString(",").ifEmpty { "-" },stale,limit,before,
                    result===projected,changes.joinToString(",").ifEmpty { "-" },total,digest.digest().hex()).joinToString("\t"))
            }
        }
    }
}
`;
const source=[prefix,units,'object ContextWindowPolicy {',code,stale.code,lines(policy,22,24),
  lines(policy,661,700),lines(policy,866,877),'fun cost(m:HarnessMessage) = tokensOf(m)',
  'fun fit(text:String,target:Int) = fitUserText(text,target)','}',
  'fun assertTrue(message:String,actual:Boolean) = check(actual) { message }',
  original,main.replace('fun main() {','fun main() { \x60giant last user message is truncated to fit the folding limit\x60()'),
].join('\n');
const result=kotlin(lib,source);
assert.equal(result.split('\n').filter(s=>s.startsWith('fit\t')).length,48);
assert.equal(result.split('\n').filter(s=>s.startsWith('sample\t')).length,24);
process.stdout.write(result);
