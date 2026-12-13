import assert from 'node:assert/strict';
import { kotlin } from './kotlin-offline.mjs';
import { byteSource } from './byte-source.mjs';
import { units } from './compact-source.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib,'usage: node tools/byte-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const { prefix,body }=byteSource(root);
const main=String.raw`
fun main() {
    check(Runtime.version().feature()==21)
    val policy=ContextWindowPolicy
    println(listOf("limit",policy.REQUEST_BODY_HARD_LIMIT_BYTES).joinToString("\t"))
    val hi=0xd83d.toChar().toString()
    val lo=0xde00.toChar().toString()
    val all=java.security.MessageDigest.getInstance("SHA-256")
    for (i in 0..65535) {
        val s=i.toChar().toString()
        for (text in listOf(s,hi+s,s+lo,hi+s+lo)) all.update(policy.scalar(text).toByte())
    }
    println("units\t"+all.digest().hex())
    for (text in listOf("",hi,lo,hi+lo,lo+hi,hi+hi+lo+lo,"\""+"\\\u0000\n\r\t","中😀","a"+hi+"b","\u001f\u007f")) {
        println(listOf("scalar",exactUnits(text).hex(),policy.scalar(text)).joinToString("\t"))
    }
    val args = Json.parseToJsonElement("{\"x\":1.00e+3,\"line\":\"\\n\"}").jsonObject
    val history=listOf(
        UserMessage("u",1,"x\n\"\\\u0001😀",listOf("fixture:中","🌙","")),
        AssistantText("a",2,"a<think>x</think>![fixture](data:image/x)end", "why\n中文"),
        ToolCall("c",3,HarnessTool.MCP,args,"r\"","inert-name"),
        ToolResult("r",4,"c",false,"text\\ok",imageDataUrl="fixture:ignored"),
        SkillSuggestion("s",5,"none","ignored","local","synthetic"),
        CapabilityEvent("e",6,CapabilityEvent.Kind.SKILL,"local"),
        ModelSwitchEvent("m",7,toLabel="local",toContextTokens=8192),
        AssistantText("a2",8,"{\"b64_json\":\"xyz\"}"),
        UserMessage("u2",9,""),
        ToolCall("c2",10,HarnessTool.READ,buildJsonObject {}),
        ToolResult("r2",11,"missing",true,"文".repeat(55))
    )
    val call=ApiToolCall("ignored","unused",ApiFunctionCall("工具1","{\"x\":\"quoted\"}"))
    val api=listOf(
        ApiMessage("user"),ApiMessage("system","s\r\n中😀"),
        ApiMessage("assistant","line\n\"","r\\",listOf(call,call),imageUrls=listOf("中","🧭","")),
        ApiMessage("tool",null,tool_call_id="ignored"),ApiMessage("unused","same"),
        ApiMessage("assistant","same",tool_calls=emptyList()),
        ApiMessage("assistant","data:image/x",reasoning_content="a"),
        ApiMessage("user","",imageUrls=listOf("fixture:abc","λ")),
        ApiMessage("tool","x",tool_calls=listOf(call.copy(id="other",type="other")))
    )
    for ((index,row) in history.withIndex()) {
        println(listOf("harness",index,row.serialType(),value(row),policy.hBytes(row)).joinToString("\t"))
    }
    for ((index,row) in api.withIndex()) {
        println(listOf("api",index,value(row),policy.aBytes(row)).joinToString("\t"))
    }
    for (kind in listOf("harness","api")) {
        val size=1 shl (if (kind=="harness") history.size else api.size)
        val digest=java.security.MessageDigest.getInstance("SHA-256")
        for (mask in 0 until size) {
            val bytes=if (kind=="harness") policy.estimateHarnessPayloadBytes(
                history.filterIndexed { index,_ -> mask and (1 shl index) != 0 })
                else policy.estimateApiPayloadBytes(api.filterIndexed { index,_ -> mask and (1 shl index) != 0 })
            digest.update((bytes.toString()+"\n").toByteArray(Charsets.US_ASCII))
        }
        println(listOf("matrix",kind,size,digest.digest().hex()).joinToString("\t"))
    }
    val retained=buildList<HarnessMessage>{
        add(ToolCall("write",1,HarnessTool.WRITE,buildJsonObject {}))
        add(ToolResult("previous",2,"write",true,"x".repeat(159)+"😀"+"y".repeat(80)))
        add(UserMessage("last",3,"😀".repeat(3450),listOf("fixture:中")))
        repeat(4) { i -> add(ToolResult("current$i",4L+i,"missing",false,"")) }
    }
    for (stale in listOf(false,true)) for(limit in listOf(0,1,803,2403,2480,4096,100000)) {
        val projected=policy.projectForUsage(retained,stale)
        val fitted=policy.truncateOversizedUserMessages(projected,limit)
        println(listOf("overlay",stale,limit,policy.estimateHarnessPayloadBytes(fitted)).joinToString("\t"))
    }
}
`;
const source=[prefix,units,'object ContextWindowPolicy {',body,
  'fun scalar(s:String)=jsonTextBytes(s)',
  'fun hBytes(h:HarnessMessage)=harnessMessagePayloadBytes(h)',
  'fun aBytes(a:ApiMessage)=apiMessagePayloadBytes(a)','}',main].join('\n');
const output=kotlin(lib,source);
for (const [kind,count] of [['harness',11],['api',9],['matrix',2],['scalar',10],['overlay',14]]) {
  assert.equal(output.split('\n').filter(s=>s.startsWith(kind+'\t')).length,count);
}
process.stdout.write(output);
