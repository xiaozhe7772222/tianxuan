// Static Kotlin field ledger and optional, checksum-pinned, server-free fixtures.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const root=process.argv[2];
assert(root, 'usage: node tools/response-fixture.mjs PATH_TO_V0_46_0 [--synthetic PATH_TO_PINNED_PAYLOADS]');
function pinned(name,oid) {
  const app=name.startsWith('di/');
  const src=app?'app':'harness';
  const scope=name.endsWith('Test')?'test':'main';
  const path=join(root,src,'src',scope,'java/top/wkbin/tianxuan',app?'':'harness',name+'.kt');
  const data=readFileSync(path);
  assert.equal(createHash('sha1').update('blob '+data.length+'\0').update(data).digest('hex'),oid,name);
  return data.toString('utf8');
}
const chat=pinned('ProviderClient','7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
const citation=pinned('knowledge/KnowledgeTurn','7a430bf9c890b2572571214279024d744571cf18');
pinned('ToolCallIdNormalizer','c94fd7c5e6f7bcb02f1931720545ee054b1db424');
pinned('ResponsesApi','da999932f7b633318ba44156f766e12c582767e8');
pinned('AnthropicApi','520b35b2fbd94a488668bd8c3a5c352160861878');
pinned('ChatApiTest','8299cd8fae1a39514e1fc815537e1c8e22e69e8f');
pinned('ResponsesApiTest','fa5216550c618a23179331da5b797353b5952ce0');
pinned('AnthropicApiTest','eb0bdd65da14ca3a7dd17e717cdd57419158dd38');
pinned('ProviderClientThinkTagTest','d36323d8c7fe42632db7450ebdfa31b4fa7124bb');
const app=pinned('di/AppModule','2f4303254a596b11e242889a039cfa8ec2f30e61');
const wiring=pinned('di/app/KoinModule','819ca912d8a1d3f0db6b4b6ee6e19300212cb5ea');
assert(wiring.includes('single<Json> { provideJson() }'));
assert(app.includes('ignoreUnknownKeys = true') && app.includes('explicitNulls = false'));
const rust=readFileSync(new URL('../src/provider_response.rs',import.meta.url),'utf8');
assert(chat.includes('BLANK_REASONING_RESIDUAL_CHARS = 16'));
assert(rust.includes('BLANK_REASONING_RESIDUAL_CHARS: usize = 16'));
const types={
  String:'String','String?':'Option<String>',Long:'i64','Long?':'Option<i64>',Int:'i32',
  ChatUsage:'ChatUsage','List<ApiToolCallSpec>':'Vec<ToolCallSpec>',
  'List<top.wkbin.tianxuan.harness.knowledge.KnowledgeCitation>':'Vec<KnowledgeCitation>',
};
const entries=[
  ['ChatResult','ChatResult',6],['ChatUsage','ChatUsage',5],
  ['ApiToolCallSpec','ToolCallSpec',3],['KnowledgeCitation','KnowledgeCitation',5],
  ['ChatCompletionResponse','',2],['ChatUsageResponse','',6],
  ['PromptTokensDetails','',1],['CompletionTokensDetails','',1],
  ['ChatChoice','',1],['ChatResponseMessage','',3],
  ['ApiToolCall','',3],['ApiFunctionCall','',2],
];
const rows=[];
for (const [name,target,count] of entries) {
  const text=(name==='KnowledgeCitation'?citation:chat).split('data class '+name+'(')[1];
  const fields=text.startsWith('val ')?text.split(')')[0]:text.split('\n)')[0];
  const original=Array.from(fields.matchAll(/\bval (\w+): ([\w.<>?]+)(?: = ([^,\n]+))?/g),m=>m.slice(1));
  assert.equal(original.length,count,name);
  if (target) {
    const body=rust.split('pub struct '+target+' {')[1].split('\n}')[0];
    const actual=Array.from(body.matchAll(/^    pub (\w+): (.+),$/gm),m=>m.slice(1));
    const mapped=original.map(([key,type])=>[key.replace(/[A-Z]/g,c=>'_'+c.toLowerCase()),types[type]]);
    assert.deepEqual(actual,mapped,target);
    original.forEach(([key,type,def],i)=>rows.push([name,key,type,def??'<required>',target,...mapped[i]]));
  } else {
    for (const [key,type,def] of original) {
      assert(rust.includes('"'+key+'"'),key);
      rows.push([name,key,type,def??'<required>','wire',key,'<read-only>']);
    }
  }
}
assert.equal(rows.length,38);
if (process.argv[3]==='--synthetic') {
  const path=resolve(process.argv[4]);
  const bytes=readFileSync(path);
  assert.equal(createHash('sha256').update(bytes).digest('hex'),'86162fdcaf4dd82bbaf832d93b43f2f6f0ebf7190d64186fb9182367702a8bc4');
  const payloads=await import(pathToFileURL(path));
  for (const scenario of ['ok','tool']) {
    for (const name of ['chat','responses']) {
      console.log([name,scenario,JSON.stringify(payloads[name](scenario,false,payloads.CHAT))].join('\t'));
    }
    const content=scenario==='ok'?[{type:'thinking',thinking:'合成测试'},{type:'text',text:'天玄 · OK 🌓'}]:
      [1,2].map(i=>({type:'tool_use',id:'call_synthetic_'+i,name:'fixture_echo',input:{text:'样本'+i}}));
    const usage={input_tokens:12,output_tokens:5,cache_read_input_tokens:3,cache_creation_input_tokens:4};
    console.log(['anthropic',scenario,JSON.stringify({content,usage})].join('\t'));
  }
} else {
  assert.equal(process.argv[3],undefined);
  console.log('source\tfield\tkotlinType\tdefault\ttarget\tmember\trustType');
  for (const row of rows) console.log(row.join('\t'));
}
