// Pinned Kotlin witnesses and independent exact-integer delay/limit vectors.
// Does not run the Kotlin client, make requests, or look at model profiles.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
const root = process.argv[2];
assert(root, 'usage: node tools/retry-fixture.mjs PATH_TO_V0_46_0');
function pinned(name, oid, test = false) {
  const file = 'harness/src/' + (test ? 'test' : 'main') + '/java/top/wkbin/tianxuan/harness/' + name + '.kt';
  const data = readFileSync(join(root, file));
  const hash = createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex');
  assert.equal(hash, oid, file);
  return data.toString('utf8');
}
const policy = pinned('effects/RetryPolicy','b29fd535b0b0f47846a3a03ff588c9aec01d4d28');
const runner = pinned('HarnessProviderRunner','da1c51d425db47b4443b9b4e2faecb7a89e3f108');
const loop = pinned('HarnessLoop','049bc7a1a25b6198c48f61a8f68e6e8c6ae21f25');
const context = pinned('ContextWindowPolicy','74699144a22016b363ffcd11bd8f8a1ad9803a1e');
pinned('ProviderClient','7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
pinned('HarnessRetryPolicyTest','2323bf9ce6d58700b3255ef481b2915f2334e17d',true);
pinned('HarnessTransientFailureTest','380a36dbdbec048c482adf77eb11e4242765c6e9',true);
pinned('HarnessRuntimePolicyTest','13de391b6815439fa78b41f8cca6c2e17aa678bc',true);
const rust = readFileSync(new URL('../src/provider_retry.rs',import.meta.url),'utf8');
const literal = text => Number(text.replaceAll('_',''));
const constants = {};
for (const name of ['LARGE_REQUEST_TOKEN_THRESHOLD','LARGE_REQUEST_MAX_RETRIES',
                    'TRANSIENT_MAX_RETRIES','EMPTY_RESPONSE_MAX_RETRIES','RETRY_BACKOFF_SEC']) {
  const value = literal(runner.split('const val '+name+' = ')[1].match(/^[\d_]+/)[0]);
  const actual = literal(rust.split('const '+name+': ')[1].split(' = ')[1].split(';')[0]);
  assert.equal(actual,value,name);
  constants[name] = value;
}
const dispatch = runner.split('while (streamed == null) {')[1].split('metrics.recordEstimatedInput(')[0];
assert.deepEqual(Array.from(dispatch.matchAll(/catch \(\w+: (\w+)\)/g),m=>m[1]), [
 'CancellationException','StreamChunkHandlingException','LlmRateLimitException',
 'LlmInvalidOutputTokensException','LlmContextOverflowException','LlmEmptyResponseException',
 'IOException','Throwable'
]);
assert.equal(Array.from(dispatch.matchAll(/resetStreamBaseline\(\)/g)).length,7);
assert.equal(Array.from(dispatch.matchAll(/netRetry\+\+/g)).length,3);
assert.equal(Array.from(dispatch.matchAll(/metrics\.streamRetry\(\)/g)).length,3);
assert(runner.includes('depth < 10'));
const images = Array.from(dispatch.matchAll(/"([^"\n]+)" in lowerMsg/g), m => m[1]);
assert.equal(images.length,9);
for (const image of images) assert(rust.includes('"' + image + '"'));
assert(loop.includes('val retryPolicy = RetryPolicy.NETWORK_DEFAULT'));
assert(context.includes('(value?.takeIf { it > 0 } ?: providerDefault).coerceAtLeast(1)'));
assert(policy.includes('RetryPolicy(enabled = true, maxRetries = 5, baseDelayMs = 1_500)'));
const shift = Number(policy.match(/\(retryNumber - 1\).coerceAtMost\((\d+)\)/)[1]);
const max = (1n << 63n) - 1n;
console.log('kind\tinputA\tinputB\tordinary\ttransientOrDisabled');
for (const tokens of [0, 63_999, 64_000, 80_000, 100_000, 2_147_483_647]) {
  for (const configured of [0,1,2,3,5,100]) {
    const ordinary = tokens >= constants.LARGE_REQUEST_TOKEN_THRESHOLD ?
      Math.min(configured, constants.LARGE_REQUEST_MAX_RETRIES) : configured;
    console.log(['limit',tokens,configured,ordinary,Math.max(ordinary,constants.TRANSIENT_MAX_RETRIES)].join('\t'));
  }
}
for (const base of [0n,1n,2n,1_000n,1_500n,max/2n,max/2n+1n,max]) {
  for (const retry of [1,2,3,4,5,53,62,63,64,2_147_483_647]) {
    const n = base << BigInt(Math.min(retry-1,shift));
    console.log(['delay',base,retry,n>max ? max : n,0].join('\t'));
  }
}
