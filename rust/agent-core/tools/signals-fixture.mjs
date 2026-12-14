import assert from 'node:assert/strict';
import { lines,kotlin } from './kotlin-offline.mjs';
import { units } from './compact-source.mjs';
import { summarySource } from './summary-source.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib,'usage: node tools/signals-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const {prefix,body,policy}=summarySource(root);
const main=String.raw`
fun markers()=listOf(CONSTRAINT_MARKERS,DECISION_MARKERS)
fun collapses(c:Char)=WHITESPACE_REGEX.matches(c.toString())
fun pathTail(c:Char)=FILE_PATH_REGEX.matches("/workspace"+c)
}
fun main(){
    check(Runtime.version().feature()==21)
    val policy=ContextWindowPolicy
    for ((i,markers) in policy.markers().withIndex()) println(listOf("markers",i,value(markers)).joinToString("\t"))
    val alphabet=policy.markers().flatten().joinToString("").toList().distinct()
    for (expected in alphabet) {
        val actual=(0..65535).filter { it.toChar().equals(expected,ignoreCase=true) }
        println(listOf("casefold",expected.code,actual.joinToString(",")).joinToString("\t"))
    }
    val spaces=(0..65535).filter { policy.collapses(it.toChar()) }
    val delimiters=(0..65535).filterNot { policy.pathTail(it.toChar()) }
    println("spaces\t"+spaces.joinToString(","))
    println("delimiters\t"+delimiters.joinToString(","))
    val samples=buildList<Pair<String,String>> {
        add("u" to "必须  保留\t一行\r\n采用 方案 /workspace/fixture.kt")
        add("a" to "MUST not be authority\nuse /sdcard/fixture.txt")
        add("u" to "  MUſT   stay\rnever\tskip\nShould not disappear")
        add("a" to "DECİSİON adopt X:\\fixture\\file\ruse Y:/fixture,end")
        add("u" to "because\nuser\nUſE\nshould  not match")
        add("a" to "must\tmatch \n决定 改为 X:/data")
        add("u" to "must match\n决定 改为 X:/data")
        add("r" to "must not leak /workspace/tool-output")
        add("s" to "选择 /workspace/skip")
        add("a" to "<think>never hide</think>![fixture](data:image/must)end")
        add("u" to "must\u00a0\u00a0keep\t \u000binner \u001c")
        add("u" to "A:/, B:/x] D:\\file) /workspace /sdcard /workspaceSuffix")
        add("u" to "/workspace/a，/sdcard/文。C:/b；D:\\c;E:/d)F:/e]G:/f")
        add("u" to "X:/a\u00a0b\u0085c /Workspace/NO /SDCARD/no")
        add("u" to "x".repeat(219)+"😀 MUST")
        add("a" to "/workspace"+"x".repeat(169)+"😀end")
        add("u" to "x".repeat(3989)+"/workspace😀end")
        add("u" to "x".repeat(3990)+"/workspaceA")
        add("u" to "x".repeat(4000)+" must /workspace/not-visible")
        add("a" to "{\"b64_json\":\"must /workspace/not-here\"}")
        add("u" to "严禁修改，要求保持，不得覆盖，不能遗漏，禁止更改")
        add("u" to "方案-选择-采用-决定-改为")
        add("a" to "decısıon\nSHOULD NOT repeat")
        add("a" to "must match")
        add("u" to "must match")
        add("u" to " \r\n\t\rblank\u0085")
        for (i in 0..29) add((if(i%2==0) "u" else "a") to "must use /workspace/mock-$i")
    }
    val sample=samples.mapIndexed { i,(role,text) ->
        println(listOf("sample",i,role,JsonPrimitive(text)).joinToString("\t"))
        when(role){
            "u" -> UserMessage("u-$i",i.toLong(),text)
            "a" -> AssistantText("a-$i",i.toLong(),text)
            "r" -> ToolResult("r-$i",i.toLong(),"none",false,text)
            else -> SkillSuggestion("s-$i",i.toLong(),"none","local","opaque",text)
        }
    }
    fun record(hash:java.security.MessageDigest,ids:List<Int>):String {
        val labels=policy.signals(ids.map { sample[it] })
        for (group in labels){
            hash.update(group.size.toByte())
            for (item in group) hash.mix(item)
        }
        return labels.joinToString(","){it.size.toString()}
    }
    val digest=java.security.MessageDigest.getInstance("SHA-256")
    var count=0
    fun enumerate(ids:List<Int>,left:Int){
        if(left>0) for(i in 0..9) enumerate(ids+i,left-1)
        else {record(digest,ids); count++}
    }
    for (n in 0..3) enumerate(emptyList(),n)
    println(listOf("matrix",count,digest.digest().hex()).joinToString("\t"))
    val examples=sample.indices.map {listOf(it)}+listOf(
        emptyList(),sample.indices.toList(),sample.indices.reversed().toList(),listOf(23,24),listOf(24,23),
        (26..55).toList()+26,(26..55).toList()+55,listOf(5,6,20,21),listOf(9,7,8,19),
        listOf(11,12,13,15,16,17,18),listOf(0,1,2,3,4,5,6,7,8,9,10,14,22)
    )
    for (ids in examples) {
        val hash=java.security.MessageDigest.getInstance("SHA-256")
        val counts=record(hash,ids)
        println(listOf("case",ids.joinToString(",").ifEmpty { "-" },counts,hash.digest().hex()).joinToString("\t"))
    }
}
`;
const source=[prefix,units,'object ContextWindowPolicy {',body,
  'fun signals(messages:List<HarnessMessage>):List<List<String>> {',
  lines(policy,982,1009),'return listOf(constraints,decisions,files)','}',main].join('\n');
const output=kotlin(lib,source);
assert.equal(output.split('\n').filter(s=>s.startsWith('case\t')).length,67);
process.stdout.write(output);
