// Node 24. Verify the fixed sample manifest against the complete pinned
// list replay. No bridge, environment observation or user data input.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
await import('./verify-replay.mjs');

const local = name=>readFileSync(new URL(name,import.meta.url),'utf8').replaceAll('\r\n','\n');
function table(name,sha) {
  const text=local(name);
  assert.equal(createHash('sha256').update(text).digest('hex'),sha,name);
  return text.trimEnd().split('\n').map(line=>line.split('\t'));
}
const first=table('first-read.tsv','ae869e877b7ddfaa7cf4b12b8d9ec28b83ac4325409c560cdcae5afdafb1dbbd');
const receipts=table('receipts.tsv','bdf312f5fb80305c59db80b97ba22416d200430381fe39c0b2567a15c55f689c');
const replay=table('replay.tsv','7f4fd3e1a1c7cc4e813fab27515dff5af83d3ea88ff44a33e78f2afa303fbe6b');
const [header,...manifest]=table('samples.tsv','b017f352ef6d1278800809372ee35dbaa8bcdf9fa6f36a4122c992dfc190885f');
assert.equal(header.join(' '),'id first receipt replay mutation expect code');
assert.equal(manifest.length,5);
assert.deepEqual(first[77],['M','same-name-first-win','/v/space','Y','-','D,B,L','-','-','ok','Alias=A/a,b=B/b,z=Z/z','3']);
const inputs=[
  ['Alias','/v/space/A/a'],['b','/v/space/B/b'],['z','/v/space/Z/z'],
];
const rows=[
  ['旧','/v/prior','-9223372036854775808','1'],
  ['Alias','/other/replaced','7','0'],
  ['alias','/other/second','7','1'],
];
const samples=[
  ['77','3690','none','three-displays','101','AgAfAr','UUU','ok','A'],
  ['1944','1984','none','empty-read','102','-','UUU','ok','E'],
  ['3607','3647','none','second-threw','103','_','UUU','!second','T'],
  ['3607','3647','after-empty','rejected','104','_','UUU','!second','T'],
  ['2494','2534','none','third-upsert-threw','105','_','UUX','!upsert','A'],
];
for(const [i,row] of manifest.entries()){
  const [rid,replayId,mutation,expect,code,profile,prefix,status,second]=samples[i];
  assert.deepEqual(row,[String(i+1),'77',rid,replayId,mutation,expect,code]);
  const events=[];
  for(const [pos,[name,path]] of inputs.entries()){
    const throws=prefix[pos]==='X';
    const time=throws?'-17':'1700000000123';
    events.push('F:'+name+':-','M:'+path+':'+time,
      ['U',name,path,time,0,throws?'!':'+'].join(':'));
  }
  const partial=status==='!upsert';
  const populated=profile==='AgAfAr';
  if(!partial)events.push(second==='T'?'R:!':populated?'R:3':'R:0');
  assert.deepEqual(receipts[rid],['77',partial?'SSU':'SSS',second,events.join(','),
    partial?'UU':'UUU',status,populated?rows.map(r=>r.join(':')).join(','):'-',partial?'0':'1']);
  const live=replay[replayId];
  assert.deepEqual(live.slice(0,5),['77',rid,profile,prefix,status]);
  if(!populated){
    assert.deepEqual(live.slice(5),['-','-','-']);
    continue;
  }
  assert.equal(live[5],'D0,D1,D2,C0,C1,C2,F0,F1,F2');
  assert.equal(live[6],'1:DLTPGB=ok,2:DLTPGB=ok,0:DLTPGB=ok');
  const displays=live[7].split('|').map(entry=>entry.split(':'));
  assert.deepEqual(displays,[
    ['1','Alias','/other/replaced','/sdcard/team/folder','12','0','FLUTTER','-'],
    ['2','alias','/other/second','/workspace/packages/example',String(BigInt.asIntN(64,2n**63n)),'1','REVERSE','006e006f00740065d800'],
    ['0','旧','/v/prior','/workspace/demo','12','1','GENERAL','-'],
  ]);
}
// A source-surface regression check, not a substitute for artifact inspection.
// Only the scalar Rust function should be public in the new module.
const source=local('../src/samples.rs');
assert.deepEqual(source.match(/^\s*pub .+$/gm)?.map(s=>s.trim()),['pub fn workspace_sample_v1(id: u32) -> i32 {']);
assert.doesNotMatch(source,/\bextern\b|\bno_mangle\b|\bexport_name\b|\binclude(?:_str|_bytes)?!|std::(?:fs|env|path|process|net)::|(?:e?print(?:ln)?|dbg)!/);
console.log(JSON.stringify({workspaceSamples:{ids:5,sevenFieldRows:3,validCodes:[101,102,103,104,105],
  unknownId:-1,unexpectedResult:-2,ffi:false,scope:'checked-in synthetic cases only'},status:'ok'}));
