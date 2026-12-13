// Deterministic unit tests only. Never read logs or contact a model.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
const root=process.argv[2];
assert(root,'usage: node tools/stream-fixture.mjs PATH_TO_V0_46_0');
function pinned(name,oid) {
  const scope=name.endsWith('Test')?'test':'main';
  const data=readFileSync(join(root,'harness/src',scope,'java/top/wkbin/tianxuan/harness',name+'.kt'));
  assert.equal(createHash('sha1').update('blob '+data.length+'\0').update(data).digest('hex'),oid,name);
  return data.toString('utf8');
}
const chat=pinned('ProviderClient','7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
const responses=pinned('ResponsesApi','da999932f7b633318ba44156f766e12c582767e8');
const claude=pinned('AnthropicApi','520b35b2fbd94a488668bd8c3a5c352160861878');
pinned('StreamBuffer','054f02c34d83515c21a692775983cb8c368f8b72');
pinned('ReasoningTimingTracker','8513d1235844327f2c7ec896d615c0368f6753bc');
pinned('ReasoningTimingTrackerTest','5a2ca6a76b56bb706706da57f7f064a8d8ab07da');
pinned('ProviderClientThinkTagTest','d36323d8c7fe42632db7450ebdfa31b4fa7124bb');
pinned('HarnessProviderRunner','da1c51d425db47b4443b9b4e2faecb7a89e3f108');
const timeouts=pinned('FirstStreamEventTimeoutTest','1a363d4526f73d76edab2971afc521f9950c026e');
const rust=readFileSync(new URL('../src/provider_stream.rs',import.meta.url),'utf8');
for(const src of [chat,responses,claude]){
  assert.equal(src.match(/firstEventState\.compareAndSet\(/g).length,2);
  assert.equal(src.match(/firstEventWatchdog\.cancel\(\)/g).length,2);
  assert(src.includes('throw SocketTimeoutException('));
}
assert.equal(chat.includes('MAX_STREAM_REASONING_CHARS = 128 * 1024'),true);
assert(chat.includes('STREAM_PUBLISH_INTERVAL_MS = 100L'));
assert(chat.includes('history.length < 200') && chat.includes('history.takeLast(300)'));
assert(chat.includes('patternLen in 12..40') && chat.includes('patternLen * 4'));
const notice=chat.split('val notice = "')[1].split('"')[0];
assert(rust.includes(notice));
const cases=Array.from(timeouts.matchAll(/assertEquals\(([\d_]+)L, ProviderClient.resolveFirstEventTimeoutMs\(([\d_]+)\)\)/g),
  m=>[m[2],m[1]].map(value=>value.replaceAll('_','')));
assert.equal(cases.length,6);
console.log('kind\targ1\targ2\texpected');
for (const [tokens,ms] of cases) console.log(['timeout',tokens,'-',ms].join('\t'));
// Direct implementation of the source's unoptimized UTF-16 repetition test.
function muted(history,chunk) {
  if (history.length<200) return false;
  const recent=history.slice(-300)+chunk;
  for(let n=12;n<=40;n++){
    const segment=recent.slice(-n);
    if (recent.length>=4*n && recent.endsWith(segment.repeat(4))) return true;
  }
  return false;
}
for (const size of [199,200,201,300,301,500]) {
  const history='x'.repeat(size-1)+'!';
  for (let n=10;n<=42;n++){
    const pattern='a'.repeat(n-1)+'b';
    const chunk=pattern.repeat(4);
    console.log(['repeat',size,n,muted(history,chunk)].join('\t'));
  }
}
