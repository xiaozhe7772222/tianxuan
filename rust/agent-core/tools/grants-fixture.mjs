// Offline source witness. No model input, device access or host calls.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
const root = process.argv[2];
assert(root, 'usage: node tools/grants-fixture.mjs PATH_TO_V0_46_0');
const main = 'harness/src/main/java/top/wkbin/tianxuan/';
const test = 'harness/src/test/java/top/wkbin/tianxuan/harness/approval/';
function pinned(file, oid) {
  const data = readFileSync(join(root, file));
  const actual = createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex');
  assert.equal(actual, oid, file);
  return data.toString('utf8');
}
const grants = pinned(main + 'harness/approval/SessionApprovalGrants.kt', '546dee18e5a41fda4eb771e628b72818d8434eeb');
const loop = pinned(main + 'harness/HarnessLoop.kt', '049bc7a1a25b6198c48f61a8f68e6e8c6ae21f25');
const executor = pinned(main + 'harness/ToolExecutor.kt', '5b1096076e30d36a52257521d8802eb2b48721c1');
const wiring = pinned(main + 'di/harness/KoinModule.kt', '20c30460184cfcb65cd5b248ba7863778521f415');
const card = pinned('feature/chat/src/main/java/top/wkbin/tianxuan/ui/chat/ApprovalRequestCard.kt', '603ad7b2d5d1b900429cf7e411757cd9c0e80e81');
pinned(test + 'SessionApprovalGrantsTest.kt', '838f62b3500ef883cdaa41aeacd3b0f199b2c006');
pinned(test + 'SessionApprovalExecutionTest.kt', '73ae43eb44cd276e7280d0068cde9e3b6e4052ca');
assert(wiring.includes('single<SessionApprovalGrants>'));
assert(loop.includes('approved && result.success && answersJson == null && rememberForSession'));
assert(loop.includes('sessionApprovalGrants.revokeSession(id)'));
assert(executor.includes('decision.required && allowApprovalRequest &&') && executor.includes('session?.workspace == workspace &&'));
assert(card.includes('rememberForSession by remember(request) { mutableStateOf(false) }'));
const names = new Set(JSON.parse('[' + grants.match(/eligibleTools = setOf\(([^)]+)\)/)[1] + ']'));
const cap = Number(grants.match(/MAX_GRANTS_PER_SESSION = (\d+)/)[1]);
const rust = readFileSync(new URL('../src/grants.rs', import.meta.url), 'utf8');
assert.equal(cap, Number(rust.match(/MAX_GRANTS_PER_SESSION: usize = (\d+)/)[1]));
assert.equal(names.size, 6);
assert(grants.includes('risk == "normal"'));
const tools = readFileSync(new URL('../tests/fixtures/tool-policy.tsv',import.meta.url),'utf8')
  .trimEnd().split('\n').slice(1).map(line => line.split('\t')[2]);
assert.equal(new Set(tools).size, 31);
for (const name of names) assert(tools.includes(name));
console.log('apiName\tnormalRiskEligible');
for (const name of tools) console.log(name + '\t' + names.has(name));
