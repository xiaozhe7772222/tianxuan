// Read only two exact Kotlin blobs. Never execute target repository code.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import assert from 'node:assert/strict';

const root = process.argv[2];
assert(root, 'usage: node tools/task-status-fixture.mjs PATH_TO_V0_46_0');
function load(path, expectedOid) {
  const data = readFileSync(join(root, path));
  const oid = createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex');
  assert.equal(oid, expectedOid, 'Not the pinned v0.46.0 blob: ' + path);
  return data.toString('utf8');
}

const entity = load('core/database/src/main/java/top/wkbin/tianxuan/core/database/task/AgentTaskEntity.kt',
                    '74db5fe29745624a02ef266695f5bc170b20c43f');
const machine = load('harness/src/main/java/top/wkbin/tianxuan/harness/task/AgentStateMachine.kt',
                     '5b0a6b4e1d0e64c5909eb6c92009006acf246ab1');
const constants = entity.split('object AgentTaskStatus {')[1];
const names = Array.from(constants.matchAll(/const val ([A-Z_]+) = "([A-Z_]+)"/g), ([, name, code]) => {
  assert.equal(name, code);
  return name;
});
assert.equal(new Set(names).size, 8);
assert.equal(names.length, 8);

const flags = Array.from(constants.matchAll(/val ([A-Z_]+) = (?:listOf|setOf)\(([^)]+)\)/g),
  ([, name, group]) => [name, new Set(group.split(', '))]);
assert.deepEqual(flags.map(([flag]) => flag), ['ACTIVE', 'RECOVERABLE', 'TERMINAL']);
const policy = machine.split('object AgentTaskTransitionPolicy {')[1].split('fun isAllowed')[0];
const edges = Array.from(policy.matchAll(/AgentTaskStatus\.([A-Z_]+) to (?:emptySet|setOf)\(([^)]*)\)/g),
  ([, from, to]) => [from, new Set(Array.from(to.matchAll(/AgentTaskStatus\.([A-Z_]+)/g), match => match[1]))]);
assert.deepEqual(edges.map(([from]) => from), names);
for (const [, members] of [...edges, ...flags]) {
  for (const name of members) assert(names.includes(name), 'Unknown status: ' + name);
}
console.log(['FROM', ...flags.map(([name]) => name), ...names].join('\t'));
for (const [from, targets] of edges) {
  console.log([from, ...flags.map(([, group]) => Number(group.has(from))),
               ...names.map(to => Number(targets.has(to)))].join('\t'));
}
