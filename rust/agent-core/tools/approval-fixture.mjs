// No credentials or network. Compare exact frozen-row fields and generate an
// independent UTF-8 SHA-256 oracle using only synthetic argument strings.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import assert from 'node:assert/strict';
const root = process.argv[2];
assert(root, 'usage: node tools/approval-fixture.mjs PATH_TO_V0_46_0 [--hashes]');
const harness = 'harness/src/main/java/top/wkbin/tianxuan/harness/';
function load(path, expectedOid) {
  const data = readFileSync(join(root,path));
  const oid = createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex');
  assert.equal(oid, expectedOid, 'Not the pinned v0.46.0 blob: ' + path);
  return data.toString('utf8');
}
const entity = load('core/database/src/main/java/top/wkbin/tianxuan/core/database/AgentApprovalEntity.kt',
                    '124eb89f64f425d7cb023fb44e5eb1faba059ee7');
const engine = load(harness + 'ApprovalPolicyEngine.kt', '58884b171d0c392ae5d7075fd1e92b93c8475b23');
const executor = load(harness + 'ToolExecutor.kt', '5b1096076e30d36a52257521d8802eb2b48721c1');
load(harness + 'approval/ApprovalResumePolicy.kt', 'e2af780e0a2cdda3b33b12fa690b045cbd592e0e');
load(harness + 'HarnessLoop.kt', '049bc7a1a25b6198c48f61a8f68e6e8c6ae21f25');
load('harness/src/test/java/top/wkbin/tianxuan/harness/approval/ApprovalResumePolicyTest.kt',
     'c52a3811906da509a4744960ce69e3e03863679c');
const rust = readFileSync(new URL('../src/approval.rs',import.meta.url),'utf8');
const input = entity.split('data class AgentApprovalRequestEntity(')[1].split('\n)')[0];
const original = Array.from(input.matchAll(/\bval (\w+): (\w+)(\??)(?: = ([^,\n]+))?,/g));
const mapped = original.map(([,key,type,nullable,initial]) => {
  const snake = key.replace(/[A-Z]/g, ch => '_' + ch.toLowerCase());
  const base = {String:"&'a str",Long:'i64'}[type];
  assert(base, type);
  return [key,type+nullable,initial ?? '<required>',snake,nullable?'Option<'+base+'>':base];
});
const fields = rust.split("pub struct Request<'a> {")[1].split('\n}')[0];
const actual = Array.from(fields.matchAll(/^    pub (\w+): (.+),$/gm),m=>[m[1],m[2]]);
assert.equal(mapped.length,15);
assert.deepEqual(actual,mapped.map(row=>row.slice(3)));
const states = Array.from(entity.matchAll(/const val STATUS_(\w+) = "([^"]+)"/g),m=>m.slice(1));
assert.equal(states.length,6);
for (const [key,id] of states) {
  const name = key[0]+key.slice(1).toLowerCase();
  assert(rust.includes('Self::'+name+' => "'+id+'"'),name);
}
for (const [source,constant] of [[engine,'APPROVAL_TTL_MS'], [executor,'QUESTION_TTL_MS']]) {
  const expression = source.split('const val '+constant+': Long = ')[1].split('L')[0];
  assert(/^\d+( \* \d+)+$/.test(expression));
  const expected=expression.split(' * ').map(Number).reduce((a,b)=>a*b);
  const found=Number(rust.split('pub const '+constant+': i64 = ')[1].split(';')[0].replaceAll('_',''));
  assert.equal(found,expected);
}
assert(engine.includes('getInstance("SHA-256")') && engine.includes('argumentsJson.toByteArray(Charsets.UTF_8)'));
if (process.argv[3] === '--hashes') {
  const cases = ['{}','{"a":1,"b":2}','{"b":2,"a":1}','{"a":1, "b":2}',
                 '{"text":"天玄😀"}','{"text":"é"}','{"text":"e\u0301"}','{"path":"notes/a.txt","content":"draft"}',
                 '{"text":"\\u0061"}','{"text":"a"}'];
  console.log('sha256\targumentsJson');
  for (const args of cases) console.log(createHash('sha256').update(args,'utf8').digest('hex') + '\t' + args);
} else {
  assert.equal(process.argv[3], undefined);
  console.log('source\tkotlinType\tdefault\ttarget\trustType');
  for (const row of mapped) console.log(row.join('\t'));
}
