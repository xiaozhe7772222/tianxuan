import assert from 'node:assert/strict';
import { kotlin,lines,pinned,pinnedAt } from './kotlin-offline.mjs';
import { boundarySource } from './boundary-source.mjs';

const [root,lib]=process.argv.slice(2);
assert(root && lib && process.argv.length===4,
  'usage: node tools/assembly-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const {prefix,code}=boundarySource(root);
const assembly=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const tests=pinned(root,'session/ApiContextAssemblerTest','7e8ee37fa2e14441198247e31400e75024fc701b');
const client=pinned(root,'ProviderClient','7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
const runner=pinned(root,'HarnessProviderRunner','da1c51d425db47b4443b9b4e2faecb7a89e3f108');
const storePath='core/datastore/src/main/java/top/wkbin/tianxuan/core/datastore/';
const store=pinnedAt(root,storePath+'SettingsDataStore.kt','79ca7170ee3392777a7cd6c828378708c3496366');
const facade=pinnedAt(root,storePath+'PreferenceFacades.kt','284535b913067fb464519500209bc212b7ee87e4');
const compacted=pinned(root,'compaction/CompactionModels','b8d3d9a73e1e2a42f8db48c9f753134180473f93');

const inventory=[];
function record(...fields){
  assert(fields.every(x=>x!==undefined && !/[\t\r\n]/.test(x)));
  inventory.push(fields.join('\t'));
}
const modelFields=[580,581,603,606,611,613,617,619];
function field(tag,file,line){
  const src=lines(file,line,line).trim();
  const match=/^(?:private val |val )?(\w+): (.*?)(?: = (.*))?,$/.exec(src);
  assert(match,tag+' field '+line);
  record(tag,line,match[1],match[2],match[3]??'-');
}
for(const i of [41,42,43,44,45,46,48]) field('constructor',assembly,i);
for(const i of [51,52,53,54,55,56,57]) field('input',assembly,i);
for(const i of modelFields) field('model-field',client,i);
// Keep names and locations only for the intentionally omitted 16 fields.
// No values from these declarations enter the Kotlin or Rust runtime.
const modelDeclarations=[];
for(let line=578;line<=630;line++){
  const name=/^    val (\w+):/.exec(lines(client,line,line))?.[1];
  if(!name) continue;
  modelDeclarations.push(line);
  if(!modelFields.includes(line))record('model-excluded',line,name,line===579?'later-builder':'outside-gate');
}
assert.equal(modelDeclarations.length,24);
assert(modelFields.every(line=>modelDeclarations.includes(line)));
for(const i of [60,61,66,72,79]) field('compacted',compacted,i);
assert(lines(compacted,82,85).includes('val summaryLayer: String'));
record('computed',82,'summaryLayer','String','getter');
for(const i of [95,97,98,99,101,107]) field('summary-request',compacted,i);
assert.equal((assembly.match(/\bthinkingMode\b/g)??[]).length,1);
assert(lines(runner,108,119).includes('contextAssembler.assemble('));
assert(lines(runner,116,116).includes('ToolCallMode.DISABLED'));
assert(lines(runner,129,129).includes('assembleFor(model)'));
assert(lines(runner,291,291).includes('assembleFor(requestModel)'));
for(const [field,adapter,row,defaultValue] of [
  ['contextCompactionEnabled',166,667,'true'],
  ['contextFoldingRatioPercent',173,723,'100'],
  ['contextBudgetTokens',172,713,'128_000'],
]){
  assert(lines(facade,adapter,adapter).includes('val '+field+' get() = store.'+field));
  assert(lines(store,row,row).includes('val '+field+':'));
  assert(lines(store,row,row).includes('?: '+defaultValue+' }'));
  record('read',field,adapter,row,defaultValue);
}

// Metadata only: never execute this Android/Room test suite or its setup.
const cases=Array.from(tests.matchAll(/^    @Test\n    fun \x60(.+?)\x60\(\) = runBlocking \{/gm));
assert.equal(cases.length,30);
assert.equal(tests.match(/^    @Test$/gm).length,cases.length);
for(const m of cases) record('android-test',tests.slice(0,m.index).split('\n').length+1,'not-run',m[1]);

// Only the selected scalars, the two original statement ranges and a
// small ordinary history. The .first() adapter is synchronous and inert.
const mock=String.raw`
private val trace=StringBuilder()
class Read<T>(val name:Char,val state:Char,val value:T){
    fun first():T {
        trace.append(name)
        return when(state) {
            'V' -> value
            'F' -> error("fixture read failed")
            'C' -> throw java.util.concurrent.CancellationException("fixture cancelled")
            else -> error("invalid synthetic state")
        }
    }
}
data class Prefs(val enabled:Boolean,val ratio:Int,val budget:Int)
class Reads(p:Prefs,states:String){
    val contextCompactionEnabled=Read('E',states[0],p.enabled)
    val contextFoldingRatioPercent=Read('R',states[1],p.ratio)
    val contextBudgetTokens=Read('B',states[2],p.budget)
}
data class Prior(val summaryLayer:String="")
val history=listOf<HarnessMessage>(
    UserMessage("u0",0,"x".repeat(120)), AssistantText("a0",1,"y".repeat(240)),
    UserMessage("u1",2,"z".repeat(60)), AssistantText("a1",3,"文".repeat(90)),
    UserMessage("u2",4,"now")
)
fun evaluate(model:ModelSlice,settingsDataStore:Reads):String{
    trace.setLength(0)
`;
const beforeBoundary=String.raw`
    check(trace.toString()=="ERB")
    val msgs=history
    val systemPrompt=""
    val compactedContext=Prior()
    val recallTokens=0
`;
const matrix=String.raw`
    return listOf(compactionEnabled,foldingRatioPercent,budgetTokens,toolCallMode.name,
        toolSchemaReserveTokens,computedKeepFromIndex).joinToString(",")
}

fun main(){
    check(Runtime.version().feature()==21)
    val models=listOf(
        ModelSlice("unknown","unlisted"),
        ModelSlice("unknown","GPT-4o",compactionKeepRecentTokens=7,compactionReserveTokens=1,visionEnabled=false),
        ModelSlice("GOOGLE","unlisted"),
        ModelSlice("anthropic","gpt-4o",contextTokens=-5,compactionKeepRecentTokens=-3,compactionReserveTokens=-1),
        ModelSlice("unknown","unlisted",contextTokens=0,compactionKeepRecentTokens=Int.MAX_VALUE,compactionReserveTokens=Int.MIN_VALUE),
        ModelSlice("unknown","unlisted",contextTokens=15000),
        ModelSlice("unknown","unlisted",contextTokens=Int.MAX_VALUE,compactionKeepRecentTokens=4,compactionReserveTokens=Int.MAX_VALUE),
        ModelSlice("unknown","unlisted",contextTokens=1,compactionKeepRecentTokens=0,compactionReserveTokens=0),
        ModelSlice("unknown","unlisted",contextTokens=404,compactionKeepRecentTokens=1,compactionReserveTokens=0,visionEnabled=false),
        ModelSlice("deepseek","source/GPT-4.1:profile")
    )
    val prefs=listOf(Prefs(true,100,128000),Prefs(false,45,15000),Prefs(true,-5,-3),
        Prefs(true,250,Int.MAX_VALUE),Prefs(false,0,0),Prefs(true,65,15000))
    for((i,m) in models.withIndex()) println(listOf("model",i,value(listOf(m.provider,m.model,
        m.contextTokens,m.compactionKeepRecentTokens,m.compactionReserveTokens,m.visionEnabled))).joinToString("\t"))
    for((i,p) in prefs.withIndex()) println(listOf("prefs",i,value(listOf(p.enabled,p.ratio,p.budget))).joinToString("\t"))
    for((i,m) in history.withIndex()) println(listOf("history",i,m.serialType(),value(m)).joinToString("\t"))
    val states=buildList{for(e in "VFC")for(r in "VFC")for(b in "VFC") add(""+e+r+b)}
    for((i,s) in states.withIndex()) println(listOf("state",i,s).joinToString("\t"))
    val output=linkedMapOf<String,Int>()
    val rows=mutableListOf<String>()
    for((i,base) in models.withIndex()) for((j,p) in prefs.withIndex()){
        for(pure in listOf(false,true)) for(mode in ToolCallMode.entries){
            val m=base.copy(pureChatMode=pure,toolCallMode=mode)
            val answers=states.map{
                val result=evaluate(m,Reads(p,it))
                output.getOrPut(result){output.size}
            }
            rows+=listOf("matrix",i,j,pure,mode.name,answers.joinToString(",")).joinToString("\t")
        }
    }
    for((result,index) in output) println(listOf("expected",index,result).joinToString("\t"))
    for(row in rows) println(row)
}
`;
const source=[prefix,'object ContextWindowPolicy {',code,'}',lines(client,661,661),
  'data class ModelSlice(',...modelFields.map(i=>lines(client,i,i)),')',
  mock,lines(assembly,59,76),beforeBoundary,lines(assembly,159,173),matrix].join('\n');
const result=kotlin(lib,source);
assert.equal(result.split('\n').filter(r=>r.startsWith('matrix\t')).length,360);
process.stdout.write(inventory.join('\n')+'\n'+result);
