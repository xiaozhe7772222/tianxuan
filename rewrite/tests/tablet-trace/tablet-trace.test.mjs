import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { APP, BASE, CASES } from './tablet-plan.mjs';
import { blank, hashFile, inspect, run } from './tablet-trace.mjs';

const hash = text => createHash('sha256').update(text).digest('hex');
const candidate = hash('not an actual APK');
function simulation() {
  const record = blank();
  record.kind = 'synthetic';
  record.candidate = { commit: hash('test commit').slice(0, 40), identity: {
    package: APP, versionCode: 1, versionName: '0.1.0-preview',
    apkSha256: candidate, signerSha256: hash('test signer'),
  } };
  record.installed = { ...record.candidate.identity };
  record.device = { sdk: 35, abi: 'arm64-v8a', pageBytes: 4096, rootUsed: false, testData: 'isolated-example' };
  record.steps.forEach((step, i) => {
    step.state = 'observed';
    step.source = i ? 'manual' : 'package-check';
    step.checks = Object.fromEntries(CASES[i].checks.map(assertion => [assertion, true]));
    step.timeUtc = new Date(Date.UTC(2026, 0, 1, 0, i)).toISOString();
    step.proofSha256 = hash('private test receipt ' + i);
    step.windowDp = i ? { width: step.id === 'medium' ? 600 :
      ['compact','ime'].includes(step.id) ? 599 : 840, height: 600 } : null;
  });
  return record;
}

const step = (trace, id) => trace.steps.find(s => s.id === id);
const reject = (change, reason) => {
  const record = simulation();
  change(record);
  assert.throws(() => inspect(record, candidate), reason);
};

test('blank plan is incomplete; it cannot impersonate tablet work', async () => {
  assert.equal(CASES.length, 22);
  assert.equal(new Set(CASES.map(c => c.id)).size, CASES.length);
  const plan = await run(['plan']);
  assert.deepEqual(plan.result, CASES);
  const template = await run(['template']);
  const report = inspect(template.result);
  assert.equal(report.observed, 0);
  assert.equal(report.pending.length, CASES.length);
  assert.equal(report.status, 'incomplete');
  assert.equal(report.fullParity, false);
});

test('a complete synthetic trace still cannot establish a physical device result', () => {
  const fake = inspect(simulation(), candidate);
  assert.equal(fake.observed, CASES.length);
  assert.equal(fake.status, 'synthetic-only');
  assert.equal(fake.independentlyVerifiedDevice, false);
  assert.equal(fake.fullParity, false);
});

test('only consistency, never proof of execution, is reported for operator-labeled data', () => {
  const fake = simulation();
  fake.kind = 'physical-tablet';
  fake.device.pageBytes = 16384;
  const report = inspect(fake, candidate);
  assert.equal(report.status, 'record-consistent');
  assert.equal(report.fullParity, false);
  assert.equal(report.independentlyVerifiedDevice, false);
});

test('wrong baseline, stale APK bytes or wrong installed identity fail closed', () => {
  assert.throws(() => inspect(simulation(), hash('other')), /local-apk-mismatch/);
  reject(r => { r.package = 'top.wkbin.tianxuan'; }, /scope/);
  reject(r => { r.baseline = '0'.repeat(40); }, /scope/);
  reject(r => { r.candidate.commit = BASE; }, /candidate/);
  reject(r => { r.installed.package = 'top.wkbin.tianxuan.dev'; }, /installed/);
  reject(r => { r.installed.signerSha256 = hash('changed'); }, /installed/);
  reject(r => { r.installed.versionCode++; }, /installed/);
  reject(r => { r.installed.apkSha256 = hash('other'); }, /installed/);
  reject(r => { r.installed = null; }, /installed/);
});

test('the gate accepts no raw device identifier, logs, privileged execution or real project', () => {
  reject(r => { r.device.serial = 'EXAMPLE'; }, /device/);
  reject(r => { r.device.rootUsed = true; }, /device/);
  reject(r => { r.device.testData = 'real-project'; }, /device/);
  reject(r => { r.device.sdk = 28; }, /device/);
  reject(r => { r.device.abi = 'x86_64'; }, /device/);
  reject(r => { r.device.pageBytes = 8192; }, /device/);
  reject(r => { r.steps[1].log = 'DO NOT RECORD'; }, /fields/);
  reject(r => { r.token = 'NOT-AN-ACTUAL-TOKEN'; }, /scope/);
});

test('actual usable dp must match width breakpoints and keyboard case', () => {
  reject(r => { step(r, 'wide').windowDp.width = 839.99; }, /not-wide/);
  reject(r => { step(r, 'medium').windowDp.width = 840; }, /not-medium/);
  reject(r => { step(r, 'compact').windowDp.width = 600; }, /not-compact/);
  reject(r => { step(r, 'compact').windowDp.height = 279; }, /not-compact/);
  reject(r => { step(r, 'ime').windowDp.width = 720; }, /not-compact-ime/);
  reject(r => { step(r, 'rotate').windowDp.width = NaN; }, /window/);
});

test('a missing, duplicate or unexplained step must not be counted as observed', () => {
  reject(r => r.steps.splice(4,1), /case-count/);
  reject(r => { r.steps[4] = r.steps[3]; }, /order/);
  reject(r => { r.steps[2].proofSha256 = r.steps[1].proofSha256; }, /proof/);
  reject(r => { r.steps[2].timeUtc = r.steps[0].timeUtc; }, /time/);
  reject(r => { r.steps[2].state = 'skipped'; }, /state/);
  reject(r => { r.steps[2].checks = {}; }, /assertions/);
  reject(r => { r.steps[2].checks[CASES[2].checks[0]] = false; }, /observation/);
  reject(r => { r.steps[2].state = 'failed'; r.steps[2].reason = 'crash'; }, /failure/);
});

test('an unavailable physical keyboard is reported as a blocker, not a pass', () => {
  const trace = simulation();
  const blocked = step(blank(), 'keyboard');
  blocked.state = 'blocked';
  blocked.timeUtc = step(trace, 'keyboard').timeUtc;
  blocked.reason = 'no-hardware-keyboard';
  Object.assign(step(trace, 'keyboard'), blocked);
  const report = inspect(trace, candidate);
  assert.equal(report.status, 'incomplete');
  assert.deepEqual(report.blocked, ['keyboard']);
  assert.equal(report.reasons.keyboard, 'no-hardware-keyboard');
  assert.equal(report.observed, 21);
});

test('a recorded failure stays visible even if later checks are pending', () => {
  const trace = simulation();
  const fail = step(trace, 'launch');
  fail.state = 'failed';
  fail.reason = 'native-bridge';
  fail.checks[CASES[1].checks[2]] = false;
  assert.throws(() => inspect(trace, candidate), /launch-not-observed/);
  trace.steps.splice(2, trace.steps.length, ...blank().steps.slice(2));
  const report = inspect(trace, candidate);
  assert.equal(report.status, 'failure-recorded');
  assert.deepEqual(report.failed, ['launch']);
  assert.equal(report.pending.length, 20);
});

test('local content digest uses actual bytes, not the file name or a supplied digest', async () => {
  const source = new URL('./tablet-plan.mjs', import.meta.url);
  assert.equal(await hashFile(source), hash(readFileSync(source)));
});
