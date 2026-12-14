// v0.46.0 only. Reads pinned Kotlin and test sources, never a provider.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
const root = process.argv[2];
assert(root, 'usage: node tools/provider-http-fixture.mjs PATH_TO_V0_46_0');
function pinned(name, oid) {
  const scope = name.endsWith('Test') ? 'test' : 'main';
  const path = join(root, 'harness/src', scope, 'java/top/wkbin/tianxuan/harness', name + '.kt');
  const data = readFileSync(path);
  assert.equal(createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex'), oid, name);
  return data.toString('utf8');
}
const chat = pinned('ProviderClient', '7d33b4fbef157d00f6ed2740fc519cd6a18834ad');
const responses = pinned('ResponsesApi', 'da999932f7b633318ba44156f766e12c582767e8');
const claude = pinned('AnthropicApi', '520b35b2fbd94a488668bd8c3a5c352160861878');
const cases = pinned('ProviderContextOverflowTest', 'cfac70ac1ee02a739d88a0c0b3961c8b0d7b723c');
pinned('ChatApiTest', '8299cd8fae1a39514e1fc815537e1c8e22e69e8f');
pinned('ResponsesApiTest', 'fa5216550c618a23179331da5b797353b5952ce0');
pinned('AnthropicApiTest', 'eb0bdd65da14ca3a7dd17e717cdd57419158dd38');
for (const source of [chat,responses,claude]) {
  assert.equal(source.split('if (!response.isSuccessful)').length - 1,2);
  assert.equal(source.split('throw ProviderClient.rateLimitException').length - 1,2);
  assert.equal(source.split('throw ProviderClient.transientHttpException').length - 1,2);
  assert.equal(source.includes('response.body.string().take(512)'),source !== claude);
  assert.equal(source.split('onCancelling = true) { call.cancel() }').length - 1,2);
}
const rust = readFileSync(new URL('../src/provider_http.rs',import.meta.url),'utf8');
const list = name => {
  const src = chat.split('val ' + name + ' = listOf(')[1].split(')')[0];
  return Array.from(src.replace(/\/\/.*$/gm,'').matchAll(/"([^"\n]+)"/g), m => m[1]);
};
console.log('kind\tvalue');
for (const [tag,name,count] of [['overflow','CONTEXT_OVERFLOW_PATTERNS',18],['limit','quotaExhausted',7],
                                ['field','names',4],['invalid','invalid',8]]) {
  const terms=list(name);
  assert.equal(terms.length,count,name);
  for (const term of terms) {
    assert(rust.includes('"' + term + '"'),term);
    console.log(tag + '\t' + term);
  }
}
const examples=cases.split('val bodies = listOf(').slice(1);
assert.equal(examples.length,2);
for (const [index,section] of examples.entries()) {
  const values=Array.from(section.split('bodies.forEach')[0].matchAll(/"""([^\n]+?)"""/g),m=>m[1]);
  assert.equal(values.length,index ? 5 : 6);
  for (const val of values) console.log((index?'negative':'positive') + '\t' + val);
}
const prefix=chat.match(/"(API [^"\n]+) \(HTTP \$code\)：\$errorMsg"/)[1];
assert(list('quotaExhausted').some(term=>prefix.includes(term)));
assert(rust.includes(prefix));
console.log('formatted429\t'+prefix);
