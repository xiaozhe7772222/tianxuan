import assert from 'node:assert/strict';
import { lines,kotlin } from './kotlin-offline.mjs';
import { units } from './compact-source.mjs';
import { summarySamples } from './summary-sample.mjs';
import { usageSource,usageSignature } from './usage-source.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib,'usage: node tools/usage-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const {prefix,tests,code,types}=usageSource(root);
const suite=[lines(tests,149,175),lines(tests,289,323),lines(tests,836,870)].join('\n');
const cases=Array.from(suite.matchAll(/@Test\s+fun (\x60.+?\x60|\w+)\(\)/g),m=>m[1]);
assert.equal(cases.length,3);
const main=String.raw`
    val p=ContextWindowPolicy
    println(listOf("defaults",signature(EffectiveContextUsage(2,3,4,5)),
        signature(p.estimateEffectiveUsage(emptyList(),128000,9,true))).joinToString("\t"))
    val sample=samples()+listOf(
        CapabilityEvent("notice",92,CapabilityEvent.Kind.MCP,"skip"),
        ModelSwitchEvent("model",93,toLabel="skip",toContextTokens=8192),
        UserMessage("img",94,"two",listOf("fixture:a","fixture:b")),
        AssistantText("answer",95,"<think>abc</think>![x](data:image/a)end","reason"),
        ToolCall("tool",96,HarnessTool.READ,buildJsonObject {},"another"),
        ToolResult("done",97,"tool",false,"result",imageDataUrl="fixture:ignored")
    )
    for ((i,m) in sample.withIndex()) {
        if(i>=92) println(listOf("extra",i,m.serialType(),value(m),p.cost(m)).joinToString("\t"))
    }
    data class Config(val budget:Int,val system:Int=0,val enabled:Boolean=true,
        val overhead:List<Int> = listOf(0,0,0,0,0,0),val ratio:Int=100,val schema:Int=6700)
    val configs=listOf(
        Config(128000,5000,false),Config(128000,5000),
        Config(128000,5000,overhead=listOf(576,3600,1400,500,800,1100)),
        Config(1),Config(0,-7),Config(-1,9,false),
        Config(14000,1200,ratio=60,schema=0),Config(8250,10,ratio=100,schema=0),
        Config(18000,100,ratio=90),Config(16384,10),
        Config(128000,300,overhead=listOf(-7000,0,0,0,0,0)),
        Config(128000,300,overhead=listOf(1,-1,0,0,0,0)),
        Config(Int.MAX_VALUE,Int.MAX_VALUE,overhead=listOf(Int.MAX_VALUE,1,0,0,0,0)),
        Config(128000,Int.MIN_VALUE,false,listOf(Int.MIN_VALUE,-1,0,0,0,0)),
        Config(128000,42,overhead=listOf(0,1,0,0,0,0),ratio=200,schema=-1)
    )
    val histories=listOf(
        listOf(),listOf(0),listOf(8,92,93),listOf(94,95,96,97),listOf(96,97),
        listOf(0,1,2,3,4,6,7),listOf(0,1,2,19,21,26,6,7),
        listOf(13,4,6),listOf(14,4,6,7),listOf(13,4,2,6),
        listOf(0,13,4),listOf(0,2,19,6,2,3,4,5,30),
        listOf(18,19,6,4,3,5,30,11),listOf(31,25,6,4,3,5,30),
        listOf(0,24,25,19,20,21,22,23,26,6,97),
        (32..61).toList(),listOf(2)+(62..91)+6,
        listOf(0,2,4,6,94,95,96,97),listOf(94,92,93,8,0,95),
        listOf(0,18)+List(12){19}+listOf(6,4,3,5,30)
    )
    for ((i,ids) in histories.withIndex()) println(listOf("history",i,ids.joinToString(",").ifEmpty { "-" }).joinToString("\t"))
    for ((index,c) in configs.withIndex()) {
        val d=c.overhead
        println(listOf("config",index,value(listOf(c.budget,c.system,c.enabled,d,c.ratio,c.schema))).joinToString("\t"))
        for ((i,ids) in histories.withIndex()) for (stale in listOf(false,true)) {
            val input=p.projectForUsage(ids.map {sample[it]},stale)
            val result=try {
                signature(p.estimateEffectiveUsage(input,c.budget,c.system,c.enabled,
                    d[0],d[1],d[2],d[3],d[4],d[5],c.ratio,c.schema))
            }catch (error:IllegalArgumentException){"nonprimitive"}
            println(listOf("row",index,i,stale,result).joinToString("\t"))
        }
    }
    val values=listOf(Int.MIN_VALUE,-1,0,1,Int.MAX_VALUE)
    val digest=java.security.MessageDigest.getInstance("SHA-256")
    val d=IntArray(8)
    var count=0
    fun visit(i:Int){
        if (i<8) for(n in values){d[i]=n;visit(i+1)}
        else{
            val b=ContextUsageBreakdown(d[0],d[1],d[2],d[3],d[4],d[5],d[6],d[7])
            digest.update((b.totalTokens.toString()+"\n").toByteArray(Charsets.US_ASCII))
            count++
        }
    }
    visit(0)
    println(listOf("sums",count,digest.digest().hex()).joinToString("\t"))
    val fallback=java.security.MessageDigest.getInstance("SHA-256")
    var cases=0
    fun run(i:Int){
        if (i<6) for(n in -1..1){d[i]=n;run(i+1)}
        else for (system in listOf(-5,0,50)){
            val u=p.estimateEffectiveUsage(emptyList(),128000,system,true,d[0],d[1],d[2],d[3],d[4],d[5])
            fallback.update((signature(u)+"\n").toByteArray(Charsets.US_ASCII))
            cases++
        }
    }
    run(0)
    println(listOf("fallback",cases,fallback.digest().hex()).joinToString("\t"))
}
`;
const source=[prefix,units,types,'object ContextWindowPolicy {',code,'fun cost(m:HarnessMessage)=tokensOf(m)','}',
  'fun assertTrue(message:String,actual:Boolean) = check(actual) {message}',
  suite.replaceAll('@Test',''),summarySamples,usageSignature,'fun main(){',...cases.map(name=>name+'()'),main].join('\n');
const result=kotlin(lib,source);
assert.equal(result.split('\n').filter(s=>s.startsWith('row\t')).length,600);
process.stdout.write(result);
