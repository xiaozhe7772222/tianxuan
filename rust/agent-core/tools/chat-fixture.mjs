// Compile only the pinned, pure display branches. No Compose, DB, provider,
// tool dispatch, approval resolver, project plugin, or network dependency.
import assert from 'node:assert/strict';
import { kotlin, lines, pinned, pinnedAt } from './kotlin-offline.mjs';

const [root, lib] = process.argv.slice(2);
assert(root && lib && process.argv.length === 4,
  'usage: node tools/chat-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
function chat(name, oid) {
  const scope = name.endsWith('Test') ? 'test' : 'main';
  return pinnedAt(root, 'feature/chat/src/' + scope + '/java/top/wkbin/tianxuan/ui/chat/' + name + '.kt', oid);
}

const messages = pinned(root, 'HarnessMessage', '9430f1f8c26b324c1e7454a82d1649c3bc1c59ef');
const image = pinnedAt(root, 'core/model/src/main/java/top/wkbin/tianxuan/core/model/ToolImageRef.kt',
  '0b8fff334ad472dc246aa74db7abe35fc60baea9');
const citation = pinned(root, 'knowledge/KnowledgeTurn', '7a430bf9c890b2572571214279024d744571cf18');
const notice = pinned(root, 'effects/ToolRecoveryNotice', '5599bf37685b65fc355675d93fc63f630f8eb3db');
const approval = pinnedAt(root, 'core/database/src/main/java/top/wkbin/tianxuan/core/database/AgentApprovalEntity.kt',
  '124eb89f64f425d7cb023fb44e5eb1faba059ee7');
const vm = chat('ChatViewModel', '944791e7beac6dab1f6af16c3f848d132c2f58f7');
const screen = chat('ChatScreen', '1b20197d450b217a6661be71b2adeb7cd1ecb02a');
const list = chat('ChatMessageList', '0c5fe09741eb36776114d1a6345c5a94001b4c30');
const life = chat('ChatToolLifecycle', '10447647716243e08dc96b790095048724683663');
const flat = chat('RoundCollapse', '7c9a0f1ece6192d72c978a9fb3e30467290af8ed');
const lifeTest = chat('ChatToolLifecycleTest', '3b046934896d6c66297d54fb6b33f24086fb8407');
const flatTest = chat('RoundCollapseTest', '4e8c5c21638fbd31091b9be32bc5630510b9d8de');
const uiTest = chat('ChatToolLifecycleUiTest', 'eb1f15e58e38c154576c85d353f7d15c174701fc');

// Inspect binding points only; do not instantiate an owner, storage or UI.
assert(lines(vm, 204, 205).includes('harnessLoop.messages'));
assert(lines(vm, 223, 229).includes('computeHiddenSuggestionIds'));
assert(lines(vm, 353, 355).includes('pendingForSession(sessionId)'));
assert(lines(vm, 874, 874).includes('navigation.busy'));
assert(lines(approval, 112, 117).includes('it.expiresAt > now'));
assert(lines(notice, 9, 25).includes('"TOOL_INTERRUPTED"'));
assert(lines(notice, 9, 25).includes('"TOOL_OUTCOME_UNKNOWN"'));
assert.equal(uiTest.match(/@Test fun /g)?.length, 4);
assert.equal(lines(list, 165, 165).trim(), 'if (initializing) {');
assert.equal(lines(list, 172, 172).trim(), 'if (messages.isEmpty()) {');
assert.equal(lines(list, 215, 215).trim(), 'is SkillSuggestion -> if (message.id !in hiddenSkillSuggestions) {');
assert.equal(lines(list, 246, 246).trim(), 'if (message.tool == HarnessTool.SUBAGENT) {');

function suite(code, name, size) {
  const methods = Array.from(code.matchAll(/@Test\s+fun (\x60[^\x60]+\x60|\w+)\(\)/g), m => m[1]);
  assert.equal(methods.length, size);
  assert(code.startsWith('class ' + name + ' {'));
  return {
    body: code.replaceAll('@Test', ''),
    run: methods.map(m => '    ' + name + '().' + m + '()').join('\n'),
  };
}
const suites = [
  suite(lines(lifeTest, 14, 74), 'ChatToolLifecycleTest', 6),
  suite(lines(flatTest, 15, 127) + '}\n', 'RoundCollapseTest', 5),
];
const labels = Array.from(lines(life, 21, 29).matchAll(/R\.string\.(\w+)/g), m => m[1]);
assert.equal(labels.length, 7);
const support = [
  'private object R { object string {',
  ...labels.map((s, i) => '    const val ' + s + ' = ' + i),
  '} }',
  'private fun <T> remember(vararg keys:Any?, block:()->T):T = block()',
  'private fun assertEquals(a:Any?, b:Any?) = check(a == b)',
  'private fun assertNull(a:Any?) = check(a == null)',
  'private fun assertTrue(value:Boolean) = check(value)',
  'private fun assertTrue(message:String, value:Boolean) = check(value) { message }',
  'private data class WaitingHint(val toolCallId:String)',
].join('\n');

const before = String.raw`
private fun sample(c:Char, mask:Int):HarnessMessage {
    fun call(id:String, kind:HarnessTool=HarnessTool.READ) =
        ToolCall(id,2L,kind,buildJsonObject {})
    fun receipt(id:String, success:Boolean, code:String?=null, waiting:Boolean=false,
                deferred:Boolean=false, time:Long=4L) = ToolResult(
        "r",time,id,success,if(success) "ok" else "??",
        awaitingApproval=waiting,approvalDeferred=deferred,
        metadata=if(code==null) emptyMap() else mapOf("errorCode" to code))
    return when(c) {
        'U' -> UserMessage("u",5L,"")
        'V' -> UserMessage("v",0L,"")
        'T' -> AssistantText("t",3L,"")
        'F' -> AssistantText("f",3L,"", totalMs=0L)
        'N' -> AssistantText("n",3L,"", totalMs=-1L)
        'A' -> call("a")
        'B' -> call("b",HarnessTool.SUBAGENT)
        'C' -> call("c")
        'D' -> call("a",HarnessTool.SUBAGENT)
        'K' -> SkillSuggestion("k",1L,"","","","")
        'P' -> CapabilityEvent("p",1L,CapabilityEvent.Kind.SKILL,"")
        'M' -> ModelSwitchEvent("m",1L,toLabel="",toContextTokens=0)
        'S' -> receipt("a",true,time=Long.MAX_VALUE)
        'E' -> receipt("a",false,time=Long.MIN_VALUE)
        'I' -> receipt("a",false,"TOOL_INTERRUPTED")
        'Q' -> receipt("a",false,"TOOL_OUTCOME_UNKNOWN",time=Long.MAX_VALUE)
        'W' -> receipt("a",true,waiting=true)
        'R' -> receipt("b",true)
        'O' -> receipt("other",true)
        'J' -> {
            val codes=listOf(null,"TOOL_INTERRUPTED","TOOL_OUTCOME_UNKNOWN","APPROVAL_UNAVAILABLE","tool_interrupted","")
            receipt("a",mask and 1 != 0,codes[mask / 8],mask and 2 != 0,mask and 4 != 0)
        }
        else -> error("not a synthetic row")
    }
}
private fun project(messages:List<HarnessMessage>, flags:Int, wait:String, hide:Boolean):String {
    val running=flags and 1 != 0
    val initializing=flags and 2 != 0
    val pendingApprovals=wait.map { WaitingHint(it.toString()) }
    val hiddenSkillSuggestions=if(hide) setOf("k") else emptySet()
    val chatRoundCollapse=false
    val expandedOverrides=emptyMap<String,Boolean>()
`;
// Encode the row branch, indices and phase only. A result lookup is by
// object identity so equal rows still expose last-in-list selection.
const after = String.raw`
    if (initializing) return "L"
    if (messages.isEmpty()) return "E"
    fun index(row:HarnessMessage?):String {
        if (row==null) return "-"
        val i=messages.indexOfFirst { it===row }
        check(i>=0)
        return i.toString()
    }
    val rows = renderItems.joinToString(",") { item ->
        check(item is ChatRenderItem.MessageItem)
        val message=item.message
        check(message===messages[item.rawIndex] && message.id==item.stableKey)
        val role = when(message){
            is UserMessage -> "U"
            is AssistantText -> "A"
            is CapabilityEvent -> "C"
            is ModelSwitchEvent -> "M"
            is SkillSuggestion -> if (message.id !in hiddenSkillSuggestions) "S" else "H"
            is ToolCall -> {
                val card=if(message.tool==HarnessTool.SUBAGENT) "B" else "T"
                card + index(toolResults[message.id]) + ":" + activity.phase(message.id).name
            }
            is ToolResult -> error("result cannot be a separate bubble")
        }
        item.rawIndex.toString()+role
    }
    return index(activity.prompt)+"/"+index(activity.latest)+"|"+rows
}
private fun signatures(code:String,mask:Int,wait:String,hide:Boolean):String {
    val messages=code.map{sample(it,mask)}
    return (0..3).joinToString("\t"){ project(messages,it,wait,hide) }
}
fun main(){
    check(Runtime.version().feature()==21)
`;
const main = String.raw`
    val first=sample('S',-1) as ToolResult
    val next=sample('Q',-1) as ToolResult
    check(first.output.length==next.output.length)
    check(first.copy(success=false,output="??",metadata=mapOf("errorCode" to "TOOL_OUTCOME_UNKNOWN"))==next)
    val named=listOf("","O","U","T","A","KPM","UAT","UAF","UAN","UATF",
        "UABC","UABCR","UAVBC","UAVBCS","UAS","UAE","UASE","UAES","UAWS","UASW",
        "UAI","UAQ","SUA","AU","FAV","UAFB","UAVD","UADW","UAWBCTF","UKAPMBCRTV",
        "UASBRCFVTA","TUAEBKPCMQV")
    check(named.size==32 && named.toSet().size==32)
    val waits=listOf("","a","b","c","aac","x")
    val cases=named.map{it to -1}+(0 until 48).map{"UABCKPJM" to it}
    for((code,mask) in cases)for(wait in waits)for(hide in listOf(false,true)){
        println(listOf("case",code.ifEmpty{"-"},mask,wait.ifEmpty{"-"},hide,
            signatures(code,mask,wait,hide)).joinToString("\t"))
    }
    // Every ordered sequence of 0..3 symbols in this finite alphabet,
    // including duplicates, dangling receipts and collisions across turns.
    val alphabet="UTFABKPMSEWIQR"
    check(alphabet.length==14 && alphabet.toSet().size==14)
    for(n in 0..3){
        val digest=java.security.MessageDigest.getInstance("SHA-256")
        var count=0
        fun visit(prefix:String) {
            if(prefix.length==n) {
                for(wait in waits)for(hide in listOf(false,true)){
                    digest.update((signatures(prefix,-1,wait,hide)+"\n").toByteArray())
                    count+=4
                }
            } else for(c in alphabet)visit(prefix+c)
        }
        visit("")
        println(listOf("all",n,count,java.util.HexFormat.of().formatHex(digest.digest())).joinToString("\t"))
    }
}
`;
const src = [
  'import kotlinx.serialization.json.buildJsonObject',
  lines(messages, 3, 195)
    .replaceAll('top.wkbin.tianxuan.core.model.ToolImageRef', 'ToolImageRef')
    .replaceAll('top.wkbin.tianxuan.harness.knowledge.KnowledgeCitation', 'KnowledgeCitation'),
  lines(image, 11, 19), lines(citation, 12, 19), support,
  lines(life, 15, 86), lines(flat, 14, 40), lines(flat, 66, 83),
  '    error("folding outside this oracle")\n}',
  ...suites.map(s => s.body), before, lines(screen, 244, 244),
  lines(screen, 927, 929), lines(list, 127, 130), after,
  ...suites.map(s => s.run), main,
].join('\n');
const out = kotlin(lib, src);
assert.equal(out.match(/^case\t/gm)?.length, 960);
assert.equal(out.match(/^all\t/gm)?.length, 4);
process.stdout.write(out);
