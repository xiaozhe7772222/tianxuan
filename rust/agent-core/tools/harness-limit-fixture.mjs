import assert from 'node:assert/strict';
import { lines,kotlin } from './kotlin-offline.mjs';
import { units } from './compact-source.mjs';
import { byteSource } from './byte-source.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib,'usage: node tools/harness-limit-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const {prefix,body,policy,tests}=byteSource(root);
const suite=lines(tests,745,784);
const cases=Array.from(suite.matchAll(/@Test\s+fun (\x60.+?\x60)\(\)/g),m=>m[1]);
assert.equal(cases.length,3);
// Arguments are inert synthetic labels only. This oracle never opens a file,
// looks up a URL, dispatches a tool or builds a real request.
const main=String.raw`
    val p=ContextWindowPolicy
    val params=listOf(
        null, "{}", """{"path":"fixture:a","command":"fixture:b"}""",
        """{"path":null,"command":"fixture:b"}""", """{"path":"","command":"fixture:b"}""",
        """{"path":{},"command":1.20e+03}""", """{"path":" \t","command":"fixture:b"}""",
        """{"command":false}""", """{"command":[1]}""", """{"path":"x\ud800"}""",
        buildJsonObject { put("path","x".repeat(179)+"😀tail") }.toString()
    )
    val names=listOf(null,""," \u3000","base","  odd name  ")
    val lengths=listOf(0,7500,7501,7580,7581,7620,7800,9000)
    for ((j,text) in params.withIndex()) {
        val raw=text?.let { Json.parseToJsonElement(it).jsonObject }
        val digest=java.security.MessageDigest.getInstance("SHA-256")
        for (name in names) for (n in lengths) for (success in listOf(false,true)) {
            digest.mix(p.active(name,raw,"x".repeat(n),success))
        }
        println(listOf("hint",j,value(text),digest.digest().hex()).joinToString("\t"))
    }
    val empty=buildJsonObject {}
    val sample=listOf<HarnessMessage>(
        UserMessage("u",0,"q"),
        ToolCall("c",1,HarnessTool.READ,buildJsonObject { put("path","fixture:value") }),
        ToolResult("small",2,"c",true,"x".repeat(7500)),
        ToolResult("edge",3,"c",true,"x".repeat(7501)),
        ToolResult("edge2",4,"c",true,"x".repeat(7580)),
        ToolResult("near",5,"c",true,"x".repeat(7581)),
        ToolResult("r1",6,"c",true,"x".repeat(9000)),
        ToolResult("r2",7,"c",false,"y".repeat(9000)),
        ToolResult("r3",8,"missing",true,"中".repeat(8800)),
        ToolResult("r4\"\n",9,"c",false,"a"+"😀".repeat(4999)+"b"),
        UserMessage("u1",10,"u1",listOf("x".repeat(11000),"中")),
        UserMessage("u2",11,"u2",listOf("y".repeat(9000))),
        AssistantText("a",12,"w".repeat(12000)),
        ToolCall("c",13,HarnessTool.MCP,buildJsonObject { put("command","fixture:other") },rawToolName=" raw "),
        ToolResult("r5",14,"c",true,"q\n".repeat(12000)),
        UserMessage("tiny",15,"",listOf("x")),
        ToolResult("long-id-"+"i".repeat(1800),16,"c",true,"x".repeat(9100)),
        ToolResult("r6",17,"c",true,"z".repeat(13000)),
        ToolResult("empty",18,"missing",true,""),
        UserMessage("giant",19,"😀".repeat(3450),listOf("y".repeat(11000))),
        ToolCall("c",20,HarnessTool.BASE,empty)
    )
    val histories=listOf(
        listOf(),listOf(0),listOf(0,1,2),listOf(0,1,3),listOf(0,1,4),listOf(0,1,5),
        listOf(0,1,6),listOf(0,1,6,7),listOf(0,1,7,6),listOf(1,6,8),listOf(1,9),
        listOf(1,6,7,8,9,10,11),listOf(1,9,13,6,0), listOf(10,11,12),listOf(11,10,0),
        listOf(12),listOf(0,15),listOf(1,6,16),listOf(1,17,10,11),listOf(1,14,8,15),
        listOf(1,14,8,13,9,10,11),listOf(20,6,10,11),listOf(1,6,9,19,18,18,18,18)
    )
    for ((i,ids) in histories.withIndex()) {
        val input=ids.map { sample[it] }
        for (mode in if (i==histories.lastIndex) listOf("raw","stale","both") else listOf("raw")) {
            val prior=p.projectForUsage(input,mode!="raw")
            val rows=p.truncateOversizedUserMessages(prior,if (mode=="both") 2300 else 0)
            val before=p.estimateHarnessPayloadBytes(rows)
            for (limit in listOf(-1,0,1,7500,7600,8000,12000,16000,17200,21000,32000,4194304,before,before-1).distinct()) {
                val after=p.enforceRequestByteBudget(rows,maxBytes=limit)
                check(rows.size==after.size)
                val changed=mutableListOf<String>()
                val hash=java.security.MessageDigest.getInstance("SHA-256")
                for (k in rows.indices){
                    val a=rows[k]
                    val b=after[k]
                    if (a===b) continue
                    val replacement=when {
                        a is ToolResult && b is ToolResult -> {
                            check(a.copy(output=b.output)==b)
                            b.output
                        }
                        a is UserMessage && b is UserMessage -> {
                            check(b.imageUrls.isEmpty() && a.copy(text=b.text,imageUrls=emptyList())==b)
                            b.text
                        }
                        else -> error("unexpected row change")
                    }
                    changed.add("$k:"+replacement.length)
                    hash.mix(replacement)
                }
                println(listOf("row",i,ids.joinToString(",").ifEmpty { "-" },mode,limit,before,rows===after,
                    changed.joinToString(",").ifEmpty { "-" },p.estimateHarnessPayloadBytes(after),hash.digest().hex()).joinToString("\t"))
            }
        }
    }
}
`;
const source=[prefix,units,'object ContextWindowPolicy {',body,lines(policy,707,751),lines(policy,832,855),
  'fun active(n:String?,a:JsonObject?,s:String,ok:Boolean) = compactActiveToolOutput(n,a,s,ok)','}',
  suite.replaceAll('@Test',''),'fun main() {',...cases.map(name=>name+'()'),main].join('\n');
const result=kotlin(lib,source);
assert.equal(result.split('\n').filter(s=>s.startsWith('hint\t')).length,11);
process.stdout.write(result);
