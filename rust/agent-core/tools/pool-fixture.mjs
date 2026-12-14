// Independent synthetic slot/time oracle. No credential input or HTTP calls.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
const root=process.argv[2];
assert(root, 'usage: node tools/pool-fixture.mjs PATH_TO_V0_46_0');
function pinned(name, oid) {
  const scope = name.endsWith('Test') ? 'test' : 'main';
  const bytes = readFileSync(join(root,'harness/src',scope,'java/top/wkbin/tianxuan/harness',name+'.kt'));
  assert.equal(createHash('sha1').update('blob '+bytes.length+'\0').update(bytes).digest('hex'),oid,name);
  return bytes.toString('utf8');
}
const src = pinned('ApiKeyScheduler','7890d721eabd7f6e9c1ef4ede4d4bf9cf8fa65d4');
const client = pinned('ProviderClient','7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
const tests = pinned('ApiKeySchedulerTest','4fe9114fc57c83a9c1c8fb7e6b63674feb28b5b0');
assert.equal(tests.match(/@Test/g).length,5);
assert.equal(client.match(/executeWithRotatedApiKey\(model, apiKeyScheduler\)/g).length,2);
assert.equal(src.match(/@Synchronized/g).length,2);
assert(src.includes('getInstance("SHA-256")'));
assert(src.includes('currentCoroutineContext().ensureActive()'));
assert(src.includes('state.requestTimes.first() <= cutoff'));
assert(src.includes('model.apiKeys.ifEmpty { listOfNotNull(model.apiKey) }'));
const constant = name => Number(src.split('const val '+name+' = ')[1].split('L')[0].replaceAll('_',''));
const window=constant('WINDOW_MILLIS');
assert.equal(window,60_000);
assert.equal(constant('DEFAULT_COOLDOWN_SECONDS'),60);
assert.equal(constant('MAX_COOLDOWN_SECONDS'),300);
// Each row is a distinct request. State is shared across overlapping pools.
// The oracle indexes A/B/C symbols only, never full credentials or their hashes.
const times=new Map(), cursors=new Map();
console.log('nowMs\tpool\trpm\tselectedIndex\twaitMs');
const pools=['AB','BA','ABC','C','BAC','CB','A','AB','BC'];
let now=1000;
for (let i=0; i<135; ++i) {
  const pool=pools[i%pools.length];
  const rpm=[1,2,1,0,3,2,4,1,2,3,2][i%11];
  now += [0,1,0,100,99,0,888,0,50,0,1,59000,200][i%13];
  const cursor=cursors.get(pool) ?? 0;
  const order=Array.from({length:pool.length},(_,j)=>(cursor+j)%pool.length);
  const candidates=order.map(index=>{
    const k=pool[index];
    const active=(times.get(k)??[]).filter(t=>now-t<window);
    return {index,k,active,wait:rpm===0 || active.length<rpm ? 0 : active[0]+window-now};
  });
  const slot=candidates.find(x=>x.wait===0);
  if (slot) {
    cursors.set(pool,(slot.index+1)%pool.length);
    times.set(slot.k,[...slot.active,now]);
  }
  console.log([now,pool,rpm,slot?.index??'-',Math.min(...candidates.map(x=>x.wait))].join('\t'));
}
