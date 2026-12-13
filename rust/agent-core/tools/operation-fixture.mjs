import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import assert from 'node:assert/strict';

const root = process.argv[2];
assert(root, 'usage: node tools/operation-fixture.mjs PATH_TO_V0_46_0');
const harness = 'harness/src/main/java/top/wkbin/tianxuan/harness/';
const db = 'core/database/src/main/java/top/wkbin/tianxuan/core/database/';
function load(path, expectedOid) {
  const data = readFileSync(join(root, path));
  const oid = createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex');
  assert.equal(oid, expectedOid, 'Not the pinned v0.46.0 blob: ' + path);
  return data.toString('utf8');
}
const models = load(harness + 'operation/OperationModels.kt', '0f6873e3f400a6fadb34bff03a13048949c44f32');
load(harness + 'operation/OperationCoordinator.kt', '88d6fb6b53a53dd0ce36dba94acb81d93eb9fa91');
load(harness + 'HarnessLoop.kt', '049bc7a1a25b6198c48f61a8f68e6e8c6ae21f25');
load(harness + 'session/SessionTreeStore.kt', '61c65557f11e40f008e46f90356378a19055a9a5');
const lanes = load(db + 'HarnessLaneEntity.kt', '31719d3982cce12b9ac12d729d0bc748ed5b10ae');
const operations = load(db + 'HarnessOperationEntity.kt', 'b2451b02a4532748431dfea3f088e51131a48cff');
const approvals = load(db + 'AgentApprovalEntity.kt', '124eb89f64f425d7cb023fb44e5eb1faba059ee7');
const rust = readFileSync(new URL('../src/operation.rs', import.meta.url), 'utf8');

console.log('record\tmember\tkotlinType\tdefaultOrId\ttarget\trustType');
let enumCount = 0;
for (const [, name, body] of models.matchAll(/enum class (\w+)\(val id: String\) \{([^}]+)\}/g)) {
  for (const [, key, value] of body.matchAll(/(\w+)\("([^"]+)"\)/g)) {
    console.log([name, key, 'String', value, name.replace(/^Operation/, ''), 'id'].join('\t'));
    enumCount++;
  }
}
assert.equal(enumCount, 15);

function checkRecord(source, name, target, projected, expectedCount) {
  const fields = source.split('data class ' + name + '(')[1].split('\n)')[0];
  const original = Array.from(fields.matchAll(/\bval (\w+): (\w+)(\??)(?: = ([^,\n]+))?,/g));
  assert.equal(original.length, expectedCount);
  const targetBody = rust.split('pub struct ' + target + "<'a> {")[1].split('\n}')[0];
  const actual = Array.from(targetBody.matchAll(/^    pub (\w+): (.+),$/gm), m => [m[1], m[2]]);
  const expected = [];
  for (const [, key, type, nullable, fallback] of original) {
    const snake = key.replace(/[A-Z]/g, ch => '_' + ch.toLowerCase());
    const base = {String:"&'a str", Int:'i32', Long:'i64', Boolean:'bool'}[type];
    assert(base);
    const included = projected === null || projected.includes(key);
    let field = included ? snake : '<outside-view>';
    let mapped = included ? (nullable ? 'Option<' + base + '>' : base) : '-';
    if (target === 'Operation' && key === 'stateJson') {
      field = 'snapshot';
      mapped = "Option<Snapshot<'a>>";
    }
    if (field !== '<outside-view>') expected.push([field, mapped]);
    console.log([name, key, type + nullable, fallback ?? '<required>', target + '.' + field, mapped].join('\t'));
  }
  assert.deepEqual(actual, expected, name);
}
checkRecord(models, 'OperationSnapshot', 'Snapshot', null, 12);
checkRecord(lanes, 'HarnessLaneEntity', 'Lane', ['sessionId','name','currentOperationId'], 8);
checkRecord(operations, 'HarnessOperationEntity', 'Operation', ['id','sessionId','laneName','status','phase','pendingEffectId','replayPolicy'], 14);
checkRecord(approvals, 'AgentApprovalRequestEntity', 'ApprovalRef', ['id','sessionId','toolCallId','operationId','status','expiresAt'], 15);
