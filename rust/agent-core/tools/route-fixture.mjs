import assert from 'node:assert/strict';
import { kotlin,lines,pinned } from './kotlin-offline.mjs';
import { domain } from './message-source.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib && process.argv.length===4,
  'usage: node tools/route-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const {src}=domain(root);
const assembly=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const reference=pinned(root,'knowledge/KnowledgeRetrieval','84c48bec79435c368c25f3acea80a5d6093cf403');
const turn=pinned(root,'knowledge/KnowledgeTurn','7a430bf9c890b2572571214279024d744571cf18');
const runner=pinned(root,'HarnessProviderRunner','da1c51d425db47b4443b9b4e2faecb7a89e3f108');
assert(lines(assembly,85,85).includes('return KnowledgeTurn.project('));
assert(lines(turn,28,28).includes('dynamicMcpTools = emptyList()'));
assert(lines(turn,38,38).includes('validatedQuestion(input)'));
assert(lines(runner,56,61).includes('KnowledgeTurn.modelFor('));
assert(lines(runner,116,116).includes('ToolCallMode.DISABLED'));

// Stop before KnowledgeTurn.project. K and I come from the original
// branch and require; E/N/B are explicitly NEW labels on fall-through.
const cases=String.raw`
        return 'K'
    }
    return when {
        msgs.isEmpty() -> 'E'
        lastUser==null -> 'N'
        lastUser.text.isBlank() && lastUser.imageUrls.isEmpty() -> 'B'
        else -> 'O'
    }
}
fun route(msgs:List<HarnessMessage>)=try{branch(msgs)}catch(_:IllegalArgumentException){'I'}
fun hash(s:String)=java.util.HexFormat.of().formatHex(
    java.security.MessageDigest.getInstance("SHA-256").digest(s.toByteArray(Charsets.UTF_8)))
fun user(text:String,images:Int=0)=UserMessage("same",10,text,List(images){""})
fun main(){
    check(Runtime.version().feature()==21)
    val allowed=(0..0x10ffff).filter{code->
        code !in 0xd800..0xdfff && KnowledgeReference.requested(String(Character.toChars(code))+"@kb:")
    }
    println("leading\t"+allowed.joinToString(","))
    val sample=listOf<HarnessMessage>(
        user(""),user("\u3000\u001c"),user("ordinary"),user("",1),
        user("@kb:#doc question"),user("\u00a0@kb:"),user("@kb:\"",1),
        user("\r\n@kb:#doc question",2),user("prefix @kb:"),
        AssistantText("same",90,"@kb:"),
        ToolCall("same",91,HarnessTool.READ,buildJsonObject{put("literal",JsonPrimitive("@kb:"))}),
        ToolResult("same",92,"same",true,"@kb:",imageDataUrl="fixture:"),
        SkillSuggestion("same",93,"a","s","d","@kb:"),
        CapabilityEvent("same",94,CapabilityEvent.Kind.MCP,"@kb:"),
        ModelSwitchEvent("same",95,toLabel="@kb:",toContextTokens=10)
    )
    for((i,m) in sample.withIndex()){
        val checked=if(m is UserMessage)hash(m.text) else "-"
        val images=if(m is UserMessage)m.imageUrls.size.toString() else "-"
        println(listOf("sample",i,m.serialType(),checked,images).joinToString("\t"))
    }
    fun report(group:String,values:String){
        val counts="ENBOKI".map{label->values.count{it==label}}
        println(listOf("totals",group,values.length,counts.joinToString(",")).joinToString("\t"))
        values.chunked(128).forEachIndexed{i,block->println(listOf("row",group,i*128,block).joinToString("\t"))}
    }
    val outputs=StringBuilder()
    fun visit(rows:List<HarnessMessage>,remaining:Int){
        if(remaining==0) outputs.append(route(rows))
        else for(m in sample) visit(rows+m,remaining-1)
    }
    for(size in 0..4) visit(emptyList(),size)
    report("ordered",outputs.toString())
    val prefixes=listOf(""," ","\t\n","\u00a0","\u001c\u001d\u001e\u001f","\u0085","\u200b",
        "\ufeff","a","x ","\u3000\u2002","💭")
    val markers=listOf("@kb:","@Kb:","@KB:","@kb","@kb：","＠kb:","@@kb:","\n@kb:","")
    val tails=listOf("","#x question","\"","@kb:"," \n","💭")
    for ((key,parts) in listOf("prefix" to prefixes,"marker" to markers,"tail" to tails)){
        println(listOf("axis",key,parts.joinToString(","){hash(it)}).joinToString("\t"))
    }
    val grid=StringBuilder()
    for(p in prefixes)for(m in markers)for(s in tails)for(n in 0..2){
        grid.append(route(listOf(user(p+m+s,n))))
    }
    report("grid",grid.toString())
}
`;
const source=[src,'object KnowledgeReference {',lines(reference,18,18),'}',
  'fun branch(msgs:List<HarnessMessage>):Char{',lines(assembly,80,84),cases].join('\n');
const output=kotlin(lib,source);
assert(output.includes('totals\tordered\t54241\t'));
assert(output.includes('totals\tgrid\t1944\t'));
process.stdout.write(output);
