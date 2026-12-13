// Reconstruct inert SSE frame sequences from pinned Kotlin test literals.
// The tool sample is renamed and receives synthetic text; never run a command.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
const root=process.argv[2];
assert(root,'usage: node tools/anthropic-sse-fixture.mjs PATH_TO_V0_46_0');
function pinned(name,oid){
  const scope=name.endsWith('Test')?'test':'main';
  const data=readFileSync(join(root,'harness/src',scope,'java/top/wkbin/tianxuan/harness',name+'.kt'));
  assert.equal(createHash('sha1').update('blob '+data.length+'\0').update(data).digest('hex'),oid,name);
  return data.toString('utf8');
}
const source=pinned('AnthropicApi','520b35b2fbd94a488668bd8c3a5c352160861878');
const tests=pinned('AnthropicApiTest','eb0bdd65da14ca3a7dd17e717cdd57419158dd38');
pinned('ProviderClient','7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
const rust=readFileSync(new URL('../src/provider_sse/anthropic.rs',import.meta.url),'utf8');
const branches=Array.from(source.split('when (event["type"]?.jsonPrimitive?.contentOrNull) {')[1].split('"message_stop" -> break')[0].matchAll(/"(\w+)" ->/g),m=>m[1]);
assert.deepEqual(branches,['message_start','message_delta','content_block_start','content_block_delta',
  'text_delta','thinking_delta','input_json_delta']);
for(const tag of [...branches,'message_stop','pause_turn']) assert(rust.includes('"'+tag+'"'),tag);
assert(source.includes('const val MAX_PAUSE_TURN_CONTINUATIONS = 8'));
assert(rust.includes('const MAX_PAUSE_TURN_CONTINUATIONS: u8 = 8;'));
const lines=tests.split('\n');
function raw(first,last) {
  return Array.from(lines.slice(first-1,last).join('\n').matchAll(/"""data: (.+?)"""/g), m=>JSON.parse(m[1]));
}
function quoted(first,last) {
  return lines.slice(first-1,last).map(line=>{
    const payload=JSON.parse(line.trim().slice('append('.length,-1));
    assert(payload.startsWith('data: '));
    return JSON.parse(payload.slice('data: '.length));
  });
}
const tool=raw(256,273);
assert.equal(tool.length,8);
assert.equal(tool[4].content_block.type,'tool_use');
tool[4].content_block.name='fixture_echo';
tool[5].delta.partial_json='{"text":';
tool[6].delta.partial_json='"sample"}';
const cases=[['tool',tool],['reasoning',raw(288,292)],['usage',raw(333,344)],
             ['pause',quoted(417,420)],['finish',quoted(423,426)]];
assert.deepEqual(cases.map(([,rows])=>rows.length),[8,3,4,4,4]);
for (const [name,rows] of cases) {
  const body=rows.map(row=>'event: '+row.type+'\r\ndata: '+JSON.stringify(row)+'\r\n\r\n').join('');
  console.log([name,JSON.stringify(body)].join('\t'));
}
