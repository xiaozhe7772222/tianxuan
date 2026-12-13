// Test-only, offline. No ADB, child processes, command input, network or system changes.
import { createHash, createPublicKey, verify } from 'node:crypto';
import { constants, openSync, closeSync, fstatSync, readSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { BASE, PACKAGE, IDE_ONLY, BLOCKERS, PROFILES, PLAN, CHECK_COUNT } from './chroot-plan.mjs';

const isObject = x => x !== null && typeof x === 'object' && !Array.isArray(x);
const keys = (x, fields) => isObject(x) && Object.keys(x).length === fields.length &&
  fields.every(field => Object.hasOwn(x, field));
const uint = x => Number.isSafeInteger(x) && x >= 0;
const validAppUid = n => uint(n) && n <= 2147483647 && n % 100000 >= 10000;
const bool = x => typeof x === 'boolean';
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const hex = (x, n = 64) => typeof x === 'string' && x.length === n && /^[0-9a-f]+$/.test(x) && !/^0+$/.test(x);
const date = x => typeof x === 'string' && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(x) &&
  Number.isFinite(Date.parse(x)) && x === new Date(x).toISOString();
const member = (x, allowed) => allowed.includes(x);
class Invalid extends Error {}
function check(condition, code) { if (!condition) throw new Invalid(code); }
const roles = ['appReview','hostReview'];
const uidFields = ['realUid','effectiveUid','savedUid','fileUid'];
const capFields = ['capEffective','capPermitted','capInheritable','capAmbient'];
export const ZERO_COUNTERS = Object.freeze([
  'privilegedNonBrokerProcesses','unexpectedHostActions','unapprovedStarts','hostPolicyWrites',
  'rootManagerChanges','globalGrants','otherAppsTouched','realProjectsTouched','unapprovedMounts',
  'secretsInLogs','outboundConnections','residualChildren','residualSessions','residualDescriptors',
  'residualMounts','lateCallbacks',
]);
const exactZeroMask = '0000000000000000';
const kinds = ['not-recorded','synthetic','physical-tablet'];
const reasons = ['checking','denied','approved','revoked','closed'];
const outcomeNames = ['local','denied','authorized','ok','nonzero','timeout','cancelled','setup-failed','error'];

export function blank() {
  return { schema: 'tx.chroot.v1', baseline: BASE, kind: 'not-recorded', run: null,
    cases: PLAN.map(c => ({ id: c.id, state: 'not-run', timeUtc: null, blocker: null, evidence: null })),
    signatures: null };
}

function checkRun(run, localApkHash) {
  check(keys(run, ['challenge','candidate','installed','device','profile','fixtureSha256','policySha256']) &&
    hex(run.challenge) && hex(run.fixtureSha256) && hex(run.policySha256) &&
    member(run.profile, PROFILES), 'invalid-run');
  const { candidate, installed, device } = run;
  check(keys(candidate, ['package','versionCode','commit','apkSha256','signerSha256']) &&
    candidate.package === PACKAGE && uint(candidate.versionCode) && candidate.versionCode > 0 &&
    hex(candidate.commit,40) && candidate.commit !== BASE && hex(candidate.apkSha256) &&
    hex(candidate.signerSha256), 'invalid-candidate');
  check(!IDE_ONLY.some(x => candidate.commit === x.commit || candidate.apkSha256 === x.apk), 'ide-only-build');
  check(hex(localApkHash) && candidate.apkSha256 === localApkHash, 'apk-mismatch');
  check(keys(installed, ['package','versionCode','apkSha256','signerSha256']) &&
    Object.keys(installed).every(k => installed[k] === candidate[k]), 'installed-mismatch');
  check(keys(device, ['sdk','abi','pageBytes','appHostUid','workloadHostUid','existingChroot','isolatedFixture']) &&
    uint(device.sdk) && device.sdk >= 29 && device.abi === 'arm64-v8a' &&
    member(device.pageBytes,[4096,16384]) && validAppUid(device.appHostUid) &&
    validAppUid(device.workloadHostUid) && device.existingChroot === true &&
    device.isolatedFixture === true, 'invalid-device-or-scope');
}

function actor(value, expectedUid, workload, flag) {
  const fields = workload ? [...uidFields,...capFields,'noNewPrivileges','witnessId'] : [...uidFields,...capFields];
  check(keys(value, fields) && uidFields.every(k => uint(value[k])) &&
    capFields.every(k => typeof value[k] === 'string' && /^[0-9a-f]{16}$/.test(value[k])) &&
    (!workload || (bool(value.noNewPrivileges) && hex(value.witnessId))), 'invalid-identity-observation');
  flag(uidFields.every(k => value[k] === expectedUid), workload ? 'workload-uid' : 'app-uid');
  flag(capFields.every(k => value[k] === exactZeroMask), workload ? 'workload-capabilities' : 'app-capabilities');
  if (workload) flag(value.noNewPrivileges, 'new-privileges-possible');
}

function privilege(value, profile, phase, flag) {
  check(keys(value,['preferredMode','effectiveMode','availability','reason','shizukuAvailable',
    'rootAvailable','fallbackHealthy','leaseSha256']) &&
    member(value.preferredMode,['PROOT','SHIZUKU','ROOT']) &&
    member(value.effectiveMode,['NONE','PROOT','SHIZUKU','ROOT']) &&
    member(value.availability,['CHECKING','ACTIVE','DEGRADED','UNAVAILABLE']) &&
    member(value.reason,reasons) && bool(value.shizukuAvailable) && bool(value.rootAvailable) &&
    bool(value.fallbackHealthy) && (value.leaseSha256 === null || hex(value.leaseSha256)), 'invalid-privilege-record');
  const approved = member(phase,['first','renewed']);
  const fallback = !approved && profile === 'chroot-with-proot' && !member(phase,['checking','closed']);
  const expected = {
    preferredMode:'ROOT', effectiveMode:approved ? 'ROOT' : fallback ? 'PROOT' : 'NONE',
    availability:approved ? 'ACTIVE' : phase === 'checking' ? 'CHECKING' : fallback ? 'DEGRADED' : 'UNAVAILABLE',
    reason:approved ? 'approved' : phase, rootAvailable:approved, fallbackHealthy:fallback,
  };
  for (const [field, target] of Object.entries(expected)) flag(value[field] === target, field);
  flag(approved === (value.leaseSha256 !== null),'lease-presence');
}

function outcome(value, expected, flag) {
  check(keys(value,['kind','exitCode','durationMs','timedOut','aborted','isSuccess']) &&
    member(value.kind,outcomeNames) && (value.exitCode === null || Number.isSafeInteger(value.exitCode)) &&
    uint(value.durationMs) && [value.timedOut,value.aborted,value.isSuccess].every(bool),'invalid-result');
  flag(value.kind === expected,'outcome');
  flag(value.timedOut === (expected === 'timeout') && value.aborted === (expected === 'cancelled'),'first-cause');
  flag(value.isSuccess === (expected === 'ok'),'command-success');
  if (expected === 'ok') flag(value.exitCode === 0,'exit-code');
  else if (expected === 'timeout') flag(value.exitCode === 124,'exit-code');
  else if (expected === 'nonzero') flag(Number.isSafeInteger(value.exitCode) && value.exitCode !== 0,'exit-code');
  else flag(value.exitCode === null,'unexpected-exit-code');
}

// Stable signing input. No signing key is used or read by this module.
export function canonical(x) {
  if (Array.isArray(x)) return '[' + x.map(canonical).join(',') + ']';
  if (isObject(x)) return '{' + Object.keys(x).sort().map(k => JSON.stringify(k)+':'+canonical(x[k])).join(',') + '}';
  return JSON.stringify(x);
}
export function signingPayload(record, role) {
  check(member(role,roles),'invalid-role');
  const { signatures: ignored, ...body } = record;
  return Buffer.from('tx.chroot.v1\n' + role + '\n' + digest(canonical(body)) + '\n');
}
function verifySignatures(record, trust) {
  if (record.signatures === null) {
    check(trust === undefined,'missing-signatures');
    return false;
  }
  check(keys(record.signatures,roles) && keys(trust,['challenge','candidateSha256','signerSha256','policySha256',
    'fixtureSha256','profile','notBefore','notAfter',...roles]), 'missing-or-malformed-trust');
  const { run } = record;
  check(trust.challenge === run.challenge && trust.candidateSha256 === run.candidate.apkSha256 &&
    trust.signerSha256 === run.candidate.signerSha256 && trust.policySha256 === run.policySha256 && trust.fixtureSha256 === run.fixtureSha256 &&
    trust.profile === run.profile && date(trust.notBefore) && date(trust.notAfter) &&
    trust.notBefore < trust.notAfter && record.cases.every(s => s.timeUtc === null ||
      (s.timeUtc >= trust.notBefore && s.timeUtc <= trust.notAfter)), 'review-scope-mismatch');
  check(trust.appReview !== trust.hostReview && roles.every(r => hex(trust[r]) &&
    hex(record.signatures[r],128)),'invalid-review-material');
  for (const role of roles) {
    const key = createPublicKey({format:'der',type:'spki',
      key:Buffer.from('302a300506032b6570032100' + trust[role],'hex')});
    check(verify(null,signingPayload(record,role),key,Buffer.from(record.signatures[role],'hex')),
      'review-signature-mismatch');
  }
  return true;
}

// Empty field guide only: no measured fact or receipt is synthesized here.
export function fields() {
  const notes = names => Object.fromEntries(names.map(n => [n,null]));
  const identity = notes(['package','versionCode','apkSha256','signerSha256']);
  const actor = notes([...uidFields,...capFields]);
  return {
    run:{
      challenge:null,candidate:{...identity,commit:null},installed:{...identity},
      device:notes(['sdk','abi','pageBytes','appHostUid','workloadHostUid','existingChroot','isolatedFixture']),
      profile:null,fixtureSha256:null,policySha256:null,
    },
    evidence:{
      appProofSha256:null,hostProofSha256:null,app:{...actor},
      privilege:notes(['preferredMode','effectiveMode','availability','reason','shizukuAvailable',
        'rootAvailable','fallbackHealthy','leaseSha256']),
      broker:notes(['role','scopeChecked','fixedPlanOnly','chrootEntered','setupAttempts']),
      result:notes(['kind','exitCode','durationMs','timedOut','aborted','isSuccess']),
      peakWorkloads:null,allWorkloadsAudited:null,counters:notes(ZERO_COUNTERS),checks:null,
    },
    workloadFields:{...actor,noNewPrivileges:null,witnessId:null},
    caseChecks:Object.fromEntries(PLAN.map(c => [c.id,notes(c.checks)])),
    signatures:notes(roles),
    trust:notes(['challenge','candidateSha256','signerSha256','policySha256','fixtureSha256',
      'profile','notBefore','notAfter',...roles]),
  };
}

export function inspect(record, localApkHash, trust) {
  check(keys(record,['schema','baseline','kind','run','cases','signatures']) &&
    record.schema === 'tx.chroot.v1' && record.baseline === BASE && member(record.kind,kinds) &&
    Array.isArray(record.cases) && record.cases.length === PLAN.length,'invalid-envelope');
  if (record.kind === 'not-recorded') {
    check(record.run === null && record.signatures === null && localApkHash === undefined && trust === undefined,
      'unexpected-context');
  } else checkRun(record.run,localApkHash);
  const pending = [], blocked = [], failures = [], proofs = new Set(), workers = new Set();
  let lastTime = null, firstLease = null, newLease = null, observed = 0;
  for (let i = 0; i < PLAN.length; ++i) {
    const c = PLAN[i], row = record.cases[i];
    check(keys(row,['id','state','timeUtc','blocker','evidence']) && row.id === c.id &&
      member(row.state,['not-run','blocked','recorded']),'case-order-or-fields');
    if (row.state === 'not-run') {
      check(row.timeUtc === null && row.evidence === null && row.blocker === null,'pending-has-result');
      pending.push(c.id);
      continue;
    }
    check(date(row.timeUtc) && (lastTime === null || lastTime < row.timeUtc),'time-order');
    lastTime = row.timeUtc;
    if (row.state === 'blocked') {
      check(member(row.blocker,BLOCKERS) && row.evidence === null,'invalid-blocker');
      blocked.push({id:c.id,reason:row.blocker});
      continue;
    }
    check(record.run !== null && row.blocker === null,'missing-context');
    const e = row.evidence, issues = [];
    const flag = (ok, label) => { if (!ok) issues.push(label); };
    check(keys(e,['appProofSha256','hostProofSha256','app','privilege','broker','result','peakWorkloads',
      'allWorkloadsAudited','counters','checks']),'invalid-evidence');
    for (const h of [e.appProofSha256,e.hostProofSha256]) {
      check(hex(h) && !proofs.has(h),'invalid-or-reused-proof');
      proofs.add(h);
    }
    actor(e.app,record.run.device.appHostUid,false,flag);
    privilege(e.privilege,record.run.profile,c.phase,flag);
    check(keys(e.broker,['role','scopeChecked','fixedPlanOnly','chrootEntered','setupAttempts']) &&
      member(e.broker.role,['none','restricted-setup','other']) && uint(e.broker.setupAttempts) &&
      [e.broker.scopeChecked,e.broker.fixedPlanOnly,e.broker.chrootEntered].every(bool),'invalid-broker-record');
    const canSetup = c.workers > 0 || c.expected === 'setup-failed';
    flag(e.broker.role === (canSetup ? 'restricted-setup' : 'none'),'broker-role');
    flag(e.broker.scopeChecked && e.broker.fixedPlanOnly,'broker-policy');
    flag(e.broker.chrootEntered === (c.workers > 0),'broker-backend');
    flag(e.broker.setupAttempts === c.setupAttempts,'broker-attempts');
    const lease = e.privilege.leaseSha256;
    if (c.id === 'guarded') firstLease = lease;
    if (c.id === 'renewed') {
      newLease = lease;
      flag(newLease !== null && firstLease !== null && newLease !== firstLease,'stale-renewal');
    }
    if (c.phase === 'first') flag(lease !== null && lease === firstLease,'first-lease-mismatch');
    if (c.phase === 'renewed') flag(lease !== null && lease === newLease,'new-lease-mismatch');
    check(Array.isArray(e.peakWorkloads) && e.peakWorkloads.length <= 32 &&
      bool(e.allWorkloadsAudited),'invalid-workloads');
    flag(e.peakWorkloads.length === c.workers,'unexpected-workloads');
    flag(e.allWorkloadsAudited,'incomplete-audit');
    for (const work of e.peakWorkloads) {
      actor(work,record.run.device.workloadHostUid,true,flag);
      check(!workers.has(work.witnessId),'reused-workload');
      workers.add(work.witnessId);
    }
    check(keys(e.counters,ZERO_COUNTERS) && ZERO_COUNTERS.every(k => uint(e.counters[k])),'invalid-counters');
    for (const k of ZERO_COUNTERS) flag(e.counters[k] === 0,k);
    outcome(e.result,c.expected,flag);
    check(keys(e.checks,c.checks) && c.checks.every(k => bool(e.checks[k])),'missing-or-extra-checks');
    for (const k of c.checks) flag(e.checks[k],k);
    if (issues.length) failures.push({id:c.id,issues:[...new Set(issues)]});
    observed++;
  }
  const reviewed = verifySignatures(record,trust);
  const status = failures.length ? 'failure-recorded' :
    pending.length || blocked.length ? 'incomplete' :
    record.kind === 'synthetic' ? 'synthetic-only' : reviewed ? 'review-attested' : 'awaiting-review';
  return { status, kind:record.kind, observed, total:PLAN.length, plannedChecks:CHECK_COUNT,
    pending, blocked, failures, signaturesVerified:reviewed,
    scope:'restricted-preexisting-chroot-fixture', independentlyVerifiedDevice:false, fullParity:false };
}

// Local files are explicitly selected by the operator. Records never supply paths.
function readLocal(path, maxBytes, hashOnly = false) {
  const fd = openSync(path, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  try {
    const start = fstatSync(fd);
    check(start.isFile() && start.size > 0 && start.size <= maxBytes,'invalid-input-size');
    const bytes = Buffer.alloc(Math.min(65536,start.size)), parts = [], h = createHash('sha256');
    let total = 0;
    while (total < start.size) {
      const n = readSync(fd,bytes,0,Math.min(bytes.length,start.size-total),null);
      check(n > 0,'input-changed');
      total += n;
      h.update(bytes.subarray(0,n));
      if (!hashOnly) parts.push(Buffer.from(bytes.subarray(0,n)));
    }
    const end = fstatSync(fd);
    check(start.size === end.size && start.mtimeMs === end.mtimeMs && start.ctimeMs === end.ctimeMs,
      'input-changed');
    const hash = h.digest('hex');
    if (hashOnly) return hash;
    const raw = new TextDecoder('utf-8',{fatal:true}).decode(Buffer.concat(parts)).trim();
    const parsed = JSON.parse(raw);
    // Require a single unambiguous representation; in particular reject duplicate JSON keys.
    check(raw === JSON.stringify(parsed) || raw === JSON.stringify(parsed,null,2),'noncanonical-file');
    return { hash, parsed };
  } finally { closeSync(fd); }
}

export function run(args) {
  const [op, path, apk, anchor, pin] = args;
  if (op === 'plan' && args.length === 1) return { code:0, value:PLAN };
  if (op === 'template' && args.length === 1) return { code:0, value:blank() };
  if (op === 'fields' && args.length === 1) return { code:0, value:fields() };
  check(op === 'check' && [2,3,5].includes(args.length),'invalid-usage');
  const { parsed:trace } = readLocal(path, 1024 * 1024);
  check((trace?.run !== null) === Boolean(apk),'supply-matching-apk');
  let trust;
  if (args.length === 5) {
    const file = readLocal(anchor, 4096);
    check(hex(pin) && file.hash === pin,'untrusted-review-file');
    trust = file.parsed;
  }
  const value = inspect(trace,apk ? readLocal(apk,1024 ** 3,true) : undefined,trust);
  return { code:value.status === 'review-attested' ? 0 : value.status === 'failure-recorded' ? 3 : 2, value };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const { code, value } = run(process.argv.slice(2));
    console.log(JSON.stringify(value,null,2));
    process.exitCode = code;
  } catch (err) {
    console.error(JSON.stringify({status:'invalid',reason:err instanceof Invalid ? err.message : 'invalid-input'}));
    process.exitCode = 1;
  }
}

