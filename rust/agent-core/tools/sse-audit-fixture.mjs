// Independent, inert oracle for exactly the sixteen checked-in input cases.
// The output contains only line positions, classes and error categories.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
const sources=[
  ['Chat','chat-sse','efed5f187911b62f7ee4164aa0ee1527776088728df4145216b092723448e53e'],
  ['Responses','responses-sse','02ea5e8149bf832d167c3ffd3519820563951f86f5e64e21d8c7a3e35d9e6016'],
  ['Anthropic','anthropic-sse','9f965417f63cec7699f7518296c503a5996727e1c645b07e559cd4aa1d64c978'],
];
const types={
  'response.output_text.delta':'ResponseText','response.reasoning_text.delta':'ResponseReasoning',
  'response.reasoning_summary_text.delta':'ResponseReasoning','response.output_item.added':'ResponseItem',
  'response.output_item.done':'ResponseItem','response.function_call_arguments.delta':'ResponseArguments',
  'response.function_call_arguments.done':'ResponseArguments','response.completed':'ResponseCompleted',
  'response.failed':'ResponseFailed','message_start':'MessageStart','message_delta':'MessageDelta',
  'content_block_start':'BlockStart','content_block_delta':'BlockDelta','message_stop':'MessageStop',
};
let count=0;
console.log('protocol\tcase\tline\tstart\tend\tkind\tissues');
for (const [protocol,file,sha] of sources) {
  const src=readFileSync(new URL('../tests/fixtures/'+file+'.tsv',import.meta.url));
  assert.equal(createHash('sha256').update(src).digest('hex'),sha);
  for (const row of src.toString('utf8').trimEnd().split('\n')){
    const [scenario,json]=row.split('\t');
    const body=JSON.parse(json);
    count++;
    if(scenario==='json-fallback'){
      assert.equal(protocol,'Chat');
      assert(Array.isArray(JSON.parse(body).choices));
      console.log([protocol,scenario,1,0,Buffer.byteLength(body),'JsonFallback','[]'].join('\t'));
      continue;
    }
    assert(body.endsWith('\r\n'));
    let offset=0;
    for(const [index,line] of body.split('\r\n').slice(0,-1).entries()){
      let kind,issues='[]';
      if(!line) kind='Blank';
      else if(line.startsWith('event:')) kind='EventName';
      else if(line==='data: [DONE]') kind='ChatDone';
      else{
        assert(line.startsWith('data: '));
        const event=JSON.parse(line.slice(6));
        if(protocol==='Chat') kind=event.error?'Error':event.choices.length?'ChatChunk':'ChatUsage';
        else kind=types[event.type]??'OtherObject';
        if(event.error)issues='[ProviderError]';
        if(event.type==='response.failed')issues='[ProviderError, IncompleteStatus]';
      }
      const end=offset+Buffer.byteLength(line);
      console.log([protocol,scenario,index+1,offset,end,kind,issues].join('\t'));
      offset=end+2;
    }
    assert.equal(offset,Buffer.byteLength(body));
  }
}
assert.equal(count,16);
