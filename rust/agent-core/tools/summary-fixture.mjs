import assert from 'node:assert/strict';
import { lines,kotlin } from './kotlin-offline.mjs';
import { units } from './compact-source.mjs';
import { summarySource } from './summary-source.mjs';
import { summarySamples } from './summary-sample.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib,'usage: node tools/summary-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const {prefix,body,tests}=summarySource(root);
const main=String.raw`
fun main(){
    historySummaryKeepsStructuredFactsAndToolSpecificFailureContext()
    val policy=ContextWindowPolicy
    val sample=samples()
    for ((index,row) in sample.withIndex()) println(listOf("sample",index,row.serialType(),value(row)).joinToString("\t"))
    val digest=java.security.MessageDigest.getInstance("SHA-256")
    var count=0
    fun visit(ids:List<Int>,left:Int){
        if (left>0) for (i in 0..9) visit(ids+i,left-1)
        else {
            val summary=policy.buildHistorySummary(ids.map { sample[it] })
            digest.mix(summary)
            count++
        }
    }
    for(n in 0..3) visit(emptyList(),n)
    println(listOf("matrix",count,digest.digest().hex()).joinToString("\t"))
    val sequences=buildList<List<Int>> {
        add(emptyList())
        for(i in sample.indices) add(listOf(i))
        for(i in listOf(2,11,12,13,14,15,16,17,18,24,29,31)){
            add(listOf(0,i,3,4,6,7))
            add(listOf(i,19,20,21,25,26))
        }
        add(listOf(0,1,2,4,6,7,8))
        add(listOf(9,10,8))
        add(listOf(0,6,22,23,28,10))
        add(listOf(2,4,3,11))
        add(listOf(13,4,3,2))
        add(listOf(2,3,13))
        add((32..61).toList())
        add(listOf(2)+(62..91))
        add((32..61).toList()+2+(62..91)+1)
        add(listOf(24)+List(24){25}+23)
        add(listOf(13,4)+List(24){30})
        add(listOf(13,4)+List(23){30})
        add(listOf(18,19,6,4,3,5,30,11))
        add(listOf(18,19,6,4,3,5,30))
        add(listOf(31,25,6,4,3,5,30))
    }
    fun write(ids:List<Int>,mode:String,n:Int){
        val all=ids.map { sample[it] }
        val cut=policy.projectForUsage(all,mode=="stale").take(n)
        val outcome=try{
            val answer=if(mode=="empty") policy.buildHistorySummary(cut,emptyMap()) else policy.buildHistorySummary(cut)
            val hash=java.security.MessageDigest.getInstance("SHA-256").digest(exactUnits(answer)).hex()
            listOf("ok",answer.length,policy.estimateTokens(answer),answer.endsWith("\n"),hash).joinToString("\t")
        } catch(error:IllegalArgumentException) {
            "nonprimitive"
        }
        println(listOf("row",ids.joinToString(",").ifEmpty { "-" },mode,n,outcome).joinToString("\t"))
    }
    for (ids in sequences) {
        write(ids,"raw",ids.size)
        if (ids.size>1) write(ids,"empty",ids.size)
    }
    for (ids in sequences.takeLast(3)) for (n in 0..ids.size) write(ids,"stale",n)
}
`;
const source=[prefix,units,'object ContextWindowPolicy {',body,'}',
  lines(tests,266,287),summarySamples,main].join('\n');
const result=kotlin(lib,source);
assert.equal(result.split('\n').filter(s=>s.startsWith('sample\t')).length,92);
process.stdout.write(result);
