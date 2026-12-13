import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import assert from 'node:assert/strict';
const root = process.argv[2];
assert(root, 'usage: node tools/replay-fixture.mjs PATH_TO_V0_46_0 [--notices]');
function load(path, expectedOid) {
  const data = readFileSync(join(root, 'harness/src/main/java/top/wkbin/tianxuan/harness', path));
  const oid = createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex');
  assert.equal(oid, expectedOid, 'Not the pinned v0.46.0 blob: ' + path);
  return data.toString('utf8');
}
const message = load('HarnessMessage.kt', '9430f1f8c26b324c1e7454a82d1649c3bc1c59ef');
const mapper = load('HarnessApiMapper.kt', 'b4450af972db209550ebdb6306ee0c9135ea702f');
const timeout = load('guard/ToolTimeoutPolicy.kt', 'd3aa9f530872b90fa3ca4c2b3949ba7ba6d7bc50');
const policy = load('effects/ToolReplayPolicy.kt', '713f183ac9bf9177d642d575f173df06ce288903');
const notices = load('effects/ToolRecoveryNotice.kt', '5599bf37685b65fc355675d93fc63f630f8eb3db');
load('effects/DanglingToolCallPlanner.kt', 'fc21aab717ece6cbfcd0061444d858cbc529cc1d');
const declarations = Array.from(message.matchAll(/@SerialName\("([^"]+)"\) ([A-Z_]+),/g));
const wire = new Map(Array.from(mapper.matchAll(/HarnessTool\.(\w+) -> "([^"]+)"/g), m => [m[1], m[2]]));
const times = new Map(Array.from(timeout.matchAll(/HarnessTool\.(\w+) to ([\d_]+)L/g), m => [m[1], m[2].replaceAll('_','')]));
const names = block => new Set(Array.from(block.matchAll(/HarnessTool\.(\w+)/g), m => m[1]));
const exempt = names(timeout.split('fun shouldEnforce')[1]);
const safe = names(policy.split('private val SAFE_TO_REPLAY')[1]);
assert.equal(declarations.length, 31);
assert.equal(wire.size, 31);
assert.equal(times.size, 31);
assert.equal(exempt.size, 3);
assert.equal(safe.size, 3);
if (process.argv[3] === '--notices') {
  const rows = Array.from(notices.matchAll(/\s+([A-Z_]+)\(\s+"([^"]+)",\s+"([^"]+)",/g), m => m.slice(1));
  assert.equal(rows.length, 4);
  console.log('notice\tcode\toutput');
  for (const row of rows) console.log(row.join('\t'));
} else {
  assert.equal(process.argv[3], undefined);
  console.log('tool\tserialName\tapiName\ttimeoutMs\tenforce\treplay');
  for (const [, serial, key] of declarations) {
    assert.equal(serial, wire.get(key));
    assert(times.has(key));
    console.log([key,serial,wire.get(key),times.get(key),!exempt.has(key),safe.has(key)?'safe':'never'].join('\t'));
  }
}
