// Reads only the pinned release and a server-free synthetic module from the
// parity branch. Verify the local module bytes before importing any function.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join,resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const [,,root,payloadPath,mode='chat']=process.argv;
assert(['chat','responses'].includes(mode));
assert(root && payloadPath,'usage: node tools/sse-fixture.mjs PATH_TO_V0_46_0 PATH_TO_PINNED_PAYLOADS [chat|responses]');
function pinned(name,oid){
  const scope=name.endsWith('Test')?'test':'main';
  const data=readFileSync(join(root,'harness/src',scope,'java/top/wkbin/tianxuan/harness',name+'.kt'));
  assert.equal(createHash('sha1').update('blob '+data.length+'\0').update(data).digest('hex'),oid,name);
  return data.toString('utf8');
}
const chat=pinned('ProviderClient','7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
pinned('ChatApiTest','8299cd8fae1a39514e1fc815537e1c8e22e69e8f');
pinned('ToolCallStreamProgressTest','21f82431c69b8f04afd4a23fc5981b313c68b4dc');
pinned('HarnessProviderRunner','da1c51d425db47b4443b9b4e2faecb7a89e3f108');
assert(chat.includes('const val TOOL_PROGRESS_INTERVAL_NANOS = 200_000_000L'));
assert(chat.includes('explicitIndex != null -> explicitIndex'));
assert(chat.includes('slotByCallId.putIfAbsent(callId, slot)'));
assert(chat.includes('else -> lastActiveSlot ?: run'));
assert(chat.includes('if (data == "[DONE]") break'));
assert(chat.includes('if (!sawSseData && !sseField)'));
assert(chat.includes('if (streamed.isBlankResponse)'));
if (mode==='responses') {
  const source=pinned('ResponsesApi','da999932f7b633318ba44156f766e12c582767e8');
  pinned('ResponsesApiTest','fa5216550c618a23179331da5b797353b5952ce0');
  const stream=source.split('when (event["type"]?.jsonPrimitive?.contentOrNull) {')[1].split('else -> Unit')[0];
  const branches=Array.from(stream.matchAll(/"(response\.[\w.]+|error)"(?=,| ->)/g),m=>m[1]);
  assert.deepEqual(branches,['response.output_text.delta','response.reasoning_text.delta',
    'response.reasoning_summary_text.delta','response.output_item.added','response.function_call_arguments.delta',
    'response.output_item.done','response.completed','response.failed','error']);
  const rust=readFileSync(new URL('../src/provider_sse/responses.rs',import.meta.url),'utf8');
  for (const branch of branches) assert(rust.includes('"'+branch+'"'));
}
const path=resolve(payloadPath);
assert.equal(createHash('sha256').update(readFileSync(path)).digest('hex'),'86162fdcaf4dd82bbaf832d93b43f2f6f0ebf7190d64186fb9182367702a8bc4');
const payloads=await import(pathToFileURL(path));
const scenarios=mode==='chat'?['ok','tool','tool-no-index','think','json-fallback','incomplete','failed']:['ok','tool','incomplete','failed'];
for(const scenario of scenarios){
  const reply=payloads[mode](scenario,true,payloads.CHAT);
  const body=Array.isArray(reply)
    ?reply.map(row=>'data: '+(row==='[DONE]'?row:JSON.stringify(row))+'\r\n\r\n').join('')
    :JSON.stringify(reply,null,2);
  console.log([scenario,JSON.stringify(body)].join('\t'));
}
