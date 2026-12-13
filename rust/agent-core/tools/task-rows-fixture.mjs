// Offline reference: execute only the two pinned UPDATE statements on synthetic
// rows in an in-memory SQLite database. No Android DB or repository code runs.
import { DatabaseSync } from 'node:sqlite';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import assert from 'node:assert/strict';

const root = process.argv[2];
assert(root, 'usage: node tools/task-rows-fixture.mjs PATH_TO_V0_46_0');
function load(path, expectedOid) {
  const data = readFileSync(join(root, path));
  const oid = createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex');
  assert.equal(oid, expectedOid, 'Not the pinned v0.46.0 blob: ' + path);
  return data.toString('utf8');
}
const dbPath = 'core/database/src/main/java/top/wkbin/tianxuan/core/database/task/';
const entity = load(dbPath + 'AgentTaskEntity.kt', '74db5fe29745624a02ef266695f5bc170b20c43f');
const repository = load(dbPath + 'AgentTaskRepository.kt', '9de3963f852d3b3a447b1f093239b887bf1ad4b1');
const dao = load(dbPath + 'AgentTaskDao.kt', '856fff39afca42147efee24eac4938e4402d10c9');
const machine = load('harness/src/main/java/top/wkbin/tianxuan/harness/task/AgentStateMachine.kt',
                     '5b0a6b4e1d0e64c5909eb6c92009006acf246ab1');
const rust = readFileSync(new URL('../src/task.rs', import.meta.url), 'utf8');

// Closed set of declaration shapes in these hash-checked files, not a general
// Kotlin parser. A changed declaration, lost field or nullable mismatch fails.
function checkRecord(source, kotlinName, rustName, count) {
  const fields = source.split('data class ' + kotlinName + '(')[1].split('\n)')[0];
  const rustFields = rust.split('pub struct ' + rustName + ' {')[1].split('\n}')[0];
  const actual = Array.from(rustFields.matchAll(/^\s*pub (\w+): (.+),$/gm), m => [m[1], m[2]]);
  const original = Array.from(fields.matchAll(/\bval (\w+): (\w+(?:<String>)?)(\??)/g));
  assert.equal(original.length, count);
  const expected = original.map(([, name, type, nullable]) => {
    const storage = {String: 'String', Long: 'i64', Float: 'f32', Int: 'i32', Boolean: 'bool',
      'List<String>': "&'static [Status]"}[type];
    assert(storage, type);
    const mapped = {title: 'Vec<u16>', status: 'Status', nextStatus: 'Status'}[name] ?? storage;
    const snake = name.replace(/[A-Z]/g, ch => '_' + ch.toLowerCase());
    return [snake, nullable ? 'Option<' + mapped + '>' : mapped];
  });
  assert.deepEqual(actual, expected, kotlinName);
  return original.map(m => m[1]);
}
const fields = checkRecord(entity, 'AgentTaskEntity', 'Task', 19);
checkRecord(repository, 'AgentTaskTransition', 'Transition', 11);
checkRecord(repository, 'AgentTaskCheckpoint', 'Checkpoint', 7);

const initial = {
  id: 't1', sessionId: 's1', title: 'Test', description: 'synthetic', status: 'QUEUED',
  createdAt: 2, updatedAt: 9, errorMessage: 'old error', progress: 0.25,
  operationId: 'old operation', startedAt: 3, completedAt: 8, nextRunAt: 40, attemptCount: 1,
  maxAttempts: 3, autoResume: 1, lastRound: 1, maxRounds: 4, statusDetail: 'old detail',
};
assert.deepEqual(Object.keys(initial), fields);
const updates = Array.from(dao.matchAll(/"""(\s*UPDATE agent_tasks[^"]+)"""/g), m => m[1]);
assert.equal(updates.length, 2);
const statuses = Array.from(entity.matchAll(/const val \w+ = "([A-Z_]+)"/g), m => m[1]);
assert.equal(statuses.length, 8);
const db = new DatabaseSync(':memory:');
db.exec('CREATE TABLE agent_tasks (' + fields.join(',') + ', PRIMARY KEY (id))');
const insert = db.prepare('INSERT OR REPLACE INTO agent_tasks VALUES (' + fields.map(x => ':' + x).join(',') + ')');
const select = db.prepare('SELECT * FROM agent_tasks');
const operations = [];
for (const method of ['Running', 'WaitingApproval', 'Recovering', 'Suspended', 'Completed', 'Failed', 'Cancelled']) {
  const body = machine.split('suspend fun mark' + method + '(')[1].split('suspend fun ')[0];
  const codes = Array.from(body.matchAll(/AgentTaskStatus\.([A-Z_]+)/g), m => m[1]);
  const nextStatus = codes.pop();
  assert(codes.length > 0 && statuses.includes(nextStatus) && codes.every(code => statuses.includes(code)));
  const values = {
    id: 't1', nextStatus, errorMessage: method === 'Failed' ? 'failure' : null,
    statusDetail: body.match(/detail(?:: String)? = "([^"]+)"/)?.[1] ?? method,
    operationId: method === 'Running' ? 'new operation' : null,
    startedAt: body.includes('startedAt = nowMs') ? 20 : null,
    completedAt: body.includes('completedAt = nowMs') ? 20 : null,
    nextRunAt: null, attemptIncrement: body.includes('incrementAttempt') ? 1 : 0, updatedAt: 20,
  };
  const params = codes.map((code, i) => { values['from' + i] = code; return ':from' + i; });
  operations.push([method, db.prepare(updates[0].replace(':expectedStatuses', params.join(','))), values]);
}
operations.push(['Checkpoint', db.prepare(updates[1]), {
  id: 't1', operationId: null, lastRound: 3, maxRounds: 4, progress: 0.75,
  statusDetail: 'checkpoint', updatedAt: 20,
}]);
console.log(['from', 'method', 'changed', ...fields].join('\t'));
for (const status of statuses) {
  for (const [method, statement, params] of operations) {
    insert.run({...initial, status});
    const {changes} = statement.run(params);
    const row = select.get();
    console.log([status, method, changes, ...fields.map(key => row[key] ?? '<null>')].join('\t'));
  }
}
db.close();
