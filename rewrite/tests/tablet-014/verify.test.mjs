import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import { inspect, run, exitCode } from './verify.mjs';
import { BUILD, IDENTITY, EDITED, ORIGINAL, MARKER, STEPS, STOP_GATES, footer } from './contract.mjs';
import { inspect as inspect013 } from '../tablet-013/verify.mjs';
import { BUILD as prior } from '../tablet-013/contract.mjs';

const load = path => readFileSync(new URL(path, import.meta.url));
const sample = name => load('./fixtures/' + name + '.ndjson');
const receipt = name => load('../../build-evidence/ide-preview-11eac7c/' + name);
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const decode = bytes => bytes.toString().trimEnd().split('\n').map(line => JSON.parse(line));
const encode = rows => Buffer.from(rows.map(row => JSON.stringify(row)).join('\n') + '\n');
const full = () => decode(sample('complete'));
const at = n => full().slice(0, n + 1);
const check = rows => inspect(encode(rows));
const reject = rows => assert.throws(() => check(rows));
const noClaims = result => {
  assert.equal(result.permissionsVerified, false);
  assert.equal(result.externalWorkspaceVerified, false);
  assert.equal(result.independentlyVerifiedDevice, false);
  assert.equal(result.fullParity, false);
};

test('identity matches the signed APK receipt, source ledger and both independent source reviews', () => {
  const apk = JSON.parse(receipt('apk-checks.json'));
  const gate = JSON.parse(receipt('input-check.json'));
  assert.equal(gate.status, 'candidate-source-consistent');
  assert.equal(gate.commit, apk.sourceCommit);
  assert.equal(BUILD.commit, gate.commit);
  assert.equal(gate.ui, '9e9f6da684475dbebb7b221afb9b036cc2857c29');
  assert.equal(gate.workspace, 'b124a5e4edc4087cf4c309ad48b5c3b2664bdcaa');
  assert.equal(gate.version, IDENTITY.versionName + '+' + IDENTITY.versionCode);
  assert.equal(BUILD.apkSha256, apk.apkSha256);
  assert.equal(BUILD.apkBytes, apk.apkBytes);
  assert.equal(BUILD.signerSha256, apk.signerCertificateSha256);
  assert.ok(apk.packageBadging[0].startsWith("package: name='" + IDENTITY.package +
    "' versionCode='5' versionName='0.1.4' "));
  assert.equal(BUILD.inputCheckSha256, sha(receipt('input-check.json')));
  assert.equal(BUILD.sourceSha256, sha(receipt('source.sha256')));
  assert.equal(gate.sourceSha256, BUILD.sourceSha256);
  assert.equal(gate.files, 113);
  assert.equal(gate.testsExecuted, false);
  assert.equal(gate.apkBuilt, false);
  assert.equal(gate.deviceVerified, false);
  const names = receipt('aot-inputs.sha256').toString().trimEnd().split('\n');
  assert.equal(names.length, 1202);
  for (const path of ['tablet_app/lib/fixture_evidence.dart', 'tablet_app/lib/main.dart',
    'flutter/tianxuan_flutter_ui/lib/src/ide_shell.dart', 'flutter/tianxuan_flutter_ui/lib/src/save_prompt.dart']) {
    const line = names.find(v => v.endsWith('  source/' + path));
    assert.ok(line && receipt('source.sha256').toString().includes(line.replace('  source/', '  ') + '\n'));
  }
});

test('0.1.3 evidence is incompatible in both directions despite the shared package and signer', () => {
  const older = load('../tablet-013/fixtures/complete.ndjson');
  assert.equal(inspect013(older).status, 'synthetic-only');
  assert.throws(() => inspect(older));
  assert.throws(() => inspect013(sample('complete')));
  assert.equal(prior.signerSha256, BUILD.signerSha256);
  assert.equal(prior.package, BUILD.package);
  assert.notEqual(prior.apkSha256, BUILD.apkSha256);
  assert.equal(inspect(sample('previous-version')).reason, 'wrong-version');
  for (const key of Object.keys(BUILD)) {
    const rows = full();
    rows[0].candidate[key] = key === 'package' ? 'other' :
      key === 'signerSha256' ? sha('other') : prior[key] ?? null;
    if (Object.hasOwn(rows[1].observation, key)) rows[1].observation[key] = rows[0].candidate[key];
    reject(rows);
  }
});

test('actual installed version, code, APK digest and signer are independent mandatory observations', () => {
  for (const [k, value, reason] of [
    ['versionName', '0.1.3', 'wrong-version'], ['versionCode', 4, 'wrong-version'],
    ['apkSha256', prior.apkSha256, 'wrong-apk'], ['signerSha256', sha('different'), 'wrong-signer'],
  ]) {
    const rows = at(1);
    rows[1].observation[k] = value;
    assert.equal(check(rows).reason, reason);
    reject([...rows, full()[2]]);
    rows[1].observation[k] = null;
    assert.equal(check(rows).reason, 'identity-unavailable');
    delete rows[1].observation[k];
    reject(rows);
  }
  const rows = at(1);
  rows[1].observation.package = 'other';
  reject(rows);
  rows[1].observation = { package: 'other', versionName: null, versionCode: null,
    apkSha256: null, signerSha256: null };
  assert.equal(check(rows).reason, 'other-package');
  rows[1].observation = null;
  assert.equal(check(rows).reason, 'identity-unavailable');
});

test('static input, entry-only, synthetic completion and physical validation are not interchangeable', () => {
  const entries = inspect(sample('entries-only'));
  assert.equal(entries.coverageInRecord.runtime, 'entry-only');
  assert.equal(entries.coverageInRecord.quickOpen, 'entry-only');
  assert.equal(entries.inputEventsInRecord, 0);
  const fixed = readdirSync(new URL('./fixtures/', import.meta.url));
  assert.equal(fixed.length, 11);
  for (const path of fixed) {
    const result = inspect(load('./fixtures/' + path));
    noClaims(result);
    assert.equal(exitCode(result), 2);
    assert.equal(result.status, path === 'static-only.ndjson' ? 'static-only' : 'synthetic-only');
  }
  const rows = decode(sample('static-only'));
  const staticOnly = check(rows);
  assert.equal(staticOnly.coverageInRecord.installedIdentityMatched, false);
  assert.equal(staticOnly.coverageInRecord.lastObservedFooter, null);
  reject([...rows, full()[1]]);
});

test('18 distinct steps, 15 attempts and exactly 13 unobscured footer observations', () => {
  const expected = [null, '00', '00', null, '00', null, null, '10', '10', '10', '10',
    '10', '10', '11', '11', '21', null, '21'];
  const rows = full();
  assert.equal(STEPS.length, 18);
  assert.equal(new Set(STEPS.map(s => s.step)).size, 18);
  let last = null, checks = 0;
  for (let i = 1; i <= 18; i++) {
    const v = expected[i - 1];
    const recorded = check(at(i));
    noClaims(recorded);
    assert.equal(recorded.status, 'synthetic-only');
    assert.equal(recorded.state, i === 18 ? 'sequence-complete' : 'partial');
    assert.equal(recorded.inputEventsInRecord, Math.max(0, i - 3));
    assert.equal(recorded.firstUnconfirmed, rows[i + 1]?.step ?? null);
    if (v !== null) {
      last = { step: rows[i].step, opens: Number(v[0]), changedSaves: Number(v[1]) };
      checks++;
    }
    assert.equal(rows[i].footer, v === null ? null : '本次临时示例 · 打开 ' + v[0] + ' 次 · 保存修改 ' + v[1] + ' 次');
    assert.equal(recorded.coverageInRecord.observedFooters, checks);
    assert.deepEqual(recorded.coverageInRecord.lastObservedFooter, last);
  }
  assert.equal(checks, 13);
});

test('every step rejects invented, missing, premature, repeated or permission-like totals', () => {
  const candidates = [null, '', 0, [1, 0], { opens: 1, saves: 0 },
    '本次临时示例 · 打开 01 次 · 保存修改 0 次', '打开已授权 · 保存修改已授权',
    '本次临时示例 · 打开 1 次 · 保存修改 0 次 · Root 已授权'];
  for (let i = 0; i <= 3; i++) for (let j = 0; j <= 3; j++) candidates.push(footer(i, j));
  for (let i = 1; i <= 18; i++) {
    const rows = at(i);
    const expected = rows[i].footer;
    for (const value of candidates) {
      if (value === expected) continue;
      rows[i].footer = value;
      reject(rows);
    }
    delete rows[i].footer;
    reject(rows);
  }
});

test('a cached tab is not a second disk open, and a clean editor cannot be counted as a save', () => {
  assert.equal(check(at(8)).coverageInRecord.cachedTabReused, false);
  assert.equal(check(at(9)).coverageInRecord.cachedTabReused, true);
  for (const change of [{ tabs: 2 }, { dirty: true }, { saveEnabled: true }, { markerOccurrences: 1 },
    { textSha256: EDITED }]) {
    const rows = at(9);
    Object.assign(rows[9].observation, change);
    reject(rows);
  }
  const rows = at(9);
  rows[9].operation = full()[14].operation;
  reject(rows);
});

test('success counters alone cannot establish a save, full-text readback, or a runtime report', () => {
  const before = '# 天玄 IDE 迁移预览\n\n在这一份隔离的示例里编辑、保存、重新打开文件。不会修改现有天玄。\n';
  assert.equal(ORIGINAL, sha(before));
  assert.equal(MARKER, 'TX014CHECK');
  assert.equal(EDITED, sha(before + MARKER));
  assert.equal(full()[10].observation.selectionStart, before.length);
  for (const [i, k, v] of [
    [8, 'textSha256', EDITED], [10, 'selectionEnd', 0], [11, 'dirty', false],
    [12, 'caption', 'Git'], [12, 'inserted', 'TX013CHECK'], [12, 'added', 0],
    [13, 'saveEnabled', false], [14, 'saving', true], [14, 'errorVisible', true],
    [15, 'savePrompt', true], [15, 'tabs', 1], [16, 'textSha256', ORIGINAL],
    [16, 'textSha256', sha(MARKER)], [16, 'markerOccurrences', 2], [18, 'textSha256', ORIGINAL],
  ]) {
    const rows = full();
    rows[i].observation[k] = v;
    reject(rows);
  }
  for (const i of [8, 14, 15, 16, 18]) {
    const rows = full();
    rows[i].observation = null;
    reject(rows);
  }
  assert.equal(check(at(14)).coverageInRecord.save, 'saved-indicator-only');
  assert.equal(check(at(15)).coverageInRecord.save, 'closed-not-reread');
  assert.equal(check(at(16)).coverageInRecord.save, 'closed-reopened-and-read');
  assert.equal(check(at(16)).firstUnconfirmed, 'runtimeAgain');
  assert.equal(check(at(17)).firstUnconfirmed, 'dismissAgain');
});

test('both read-only panels must be real observations with no result, grant or refresh control', () => {
  for (const i of [4, 17]) {
    for (const [key, value] of Object.entries({
      title: '权限', host: '已授权', notice: '', metrics: 1, refreshControl: true,
      grantPrompt: true, projectRead: true, projectWrite: true, backend: 'chroot',
    })) {
      const rows = full();
      rows[i].observation[key] = value;
      reject(rows);
    }
  }
  assert.equal(check(at(16)).coverageInRecord.runtime, 'read-only-no-report');
  assert.equal(check(at(17)).coverageInRecord.runtime, 'no-report-before-and-after');
});

function stopped(row, gate) {
  return { ...row, gate, operation: null, postGate: null, state: 'stop', observation: null, footer: null };
}

test('screen off, locked and other foreground app stop with no inputs; no refocus before save', () => {
  for (const name of ['screen-off', 'locked', 'other-app']) {
    const result = inspect(sample(name));
    assert.equal(result.reason, name);
    assert.equal(result.state, 'blocked');
    assert.equal(result.inputEventsInRecord, 0);
    assert.equal(result.coverageInRecord.lastObservedFooter, null);
  }
  const mid = inspect(sample('lost-before-save'));
  assert.equal(mid.reason, 'other-app');
  assert.equal(mid.firstUnconfirmed, 'save');
  assert.equal(mid.inputEventsInRecord, 10);
  assert.equal(mid.coverageInRecord.save, 'not-observed');
  assert.deepEqual(mid.coverageInRecord.lastObservedFooter, { step: 'editor', opens: 1, changedSaves: 0 });
});

test('all 11 unsafe gates before all 18 steps forbid input, result claims, footer or continuation', () => {
  assert.equal(Object.keys(STOP_GATES).length, 11);
  for (const [reason, gate] of Object.entries(STOP_GATES)) {
    for (let i = 1; i <= STEPS.length; i++) {
      const rows = at(i);
      const original = rows[i];
      rows[i] = stopped(original, gate);
      const result = check(rows);
      assert.equal(result.reason, reason);
      assert.equal(result.inputEventsInRecord, Math.max(0, i - 4));
      assert.equal(result.completedSteps, i - 1);
      if (i < STEPS.length) reject([...rows, full()[i + 1]]);
      rows[i].operation = original.operation ?? { kind: 'wake' };
      reject(rows);
      rows[i] = { ...original, gate };
      reject(rows);
      rows[i] = { ...stopped(original, gate), footer: footer(0, 0) };
      reject(rows);
    }
  }
});

test('same process with another example, missing continuity and a restarted process are distinct stops', () => {
  const old = inspect(sample('replaced-example'));
  assert.equal(old.reason, 'example-changed');
  assert.equal(old.coverageInRecord.save, 'closed-not-reread');
  for (let i = 3; i <= STEPS.length; i++) {
    for (const [field, value, why] of [
      ['instance', 'other-process', 'process-changed'],
      ['example', 'other-example', 'example-changed'], ['example', null, 'example-unknown'],
    ]) {
      const rows = at(i);
      rows[i].gate[field] = value;
      reject(rows);
      rows[i] = stopped(rows[i], rows[i].gate);
      assert.equal(check(rows).reason, why);
      if (i < STEPS.length) reject([...rows, full()[i + 1]]);
    }
  }
});

test('all 15 attempted actions need fresh same-process, same-example foreground after input', () => {
  for (let i = 4; i <= 18; ++i) {
    const rows = at(i);
    const gate = rows[i].gate;
    for (const value of [null, ...Object.values(STOP_GATES), { ...gate, example: null },
      { ...gate, example: 'other-example' }, { ...gate, instance: 'other-process' }]) {
      rows[i].postGate = value;
      reject(rows);
    }
    Object.assign(rows[i], { state: 'failed', postGate: null, footer: null, observation: { reason: 'target-lost' } });
    const failure = check(rows);
    assert.equal(failure.state, 'failure-recorded');
    assert.equal(failure.inputEventsInRecord, i - 3);
    assert.equal(failure.completedSteps, i - 1);
    assert.deepEqual(failure.coverageInRecord, check(at(i - 1)).coverageInRecord);
    rows[i].footer = full()[i].footer ?? footer(0, 0);
    reject(rows);
  }
});

test('a rejected read on first open or reopen cannot increment opens or claim a readback', () => {
  const first = decode(sample('read-rejected'));
  for (const i of [8, 16]) {
    const rows = at(i);
    rows[i] = { ...rows[i], state: 'failed', observation: first[8].observation,
      footer: i === 8 ? footer(0, 0) : footer(1, 1) };
    const result = check(rows);
    assert.equal(result.reason, 'read-rejected');
    assert.equal(result.coverageInRecord.lastObservedFooter.opens, i === 8 ? 0 : 1);
    assert.equal(result.coverageInRecord.save, i === 8 ? 'not-observed' : 'closed-not-reread');
    assert.equal(result.state, 'failure-recorded');
    assert.equal(exitCode(result), 2); // not physical evidence
    reject([...rows, full()[i + 1]]);
    rows[i].footer = full()[i].footer;
    reject(rows);
  }
});

test('observed conflict needs the actual error, retained dirty draft and unchanged 1/0 counts', () => {
  const failed = decode(sample('save-conflict'));
  const result = check(failed);
  assert.equal(result.state, 'failure-recorded');
  assert.equal(result.reason, 'save-conflict');
  assert.equal(result.coverageInRecord.save, 'not-observed');
  assert.deepEqual(result.coverageInRecord.lastObservedFooter, { step: 'save', opens: 1, changedSaves: 0 });
  reject([...failed, full()[15]]);
  for (const [key, value] of Object.entries({ dirty: false, message: '', textSha256: ORIGINAL, errorVisible: false })) {
    const rows = structuredClone(failed);
    rows[14].observation[key] = value;
    reject(rows);
  }
  for (const [key, value] of [['footer', footer(1, 1)], ['postGate', null], ['state', 'recorded']]) {
    const rows = structuredClone(failed);
    rows[14][key] = value;
    reject(rows);
  }
  const other = at(8);
  Object.assign(other[8], { state: 'failed', observation: failed[14].observation, footer: footer(0, 0) });
  reject(other);
});

// In-memory parser shape only. The records are never serialized to a fixture or
// offered as device evidence. All exported records are static or synthetic.
function shape(rows = full()) {
  const [header, ...events] = rows;
  header.origin = 'physical-tablet';
  header.run = sha('unit-only run').slice(0, 32);
  for (const event of events) {
    event.source = event.state === 'stop' || event.step === 'foreground' ? 'device-state' :
      event.step === 'installed' ? 'package-check' : 'manual';
    event.run = header.run;
    event.timeUtc = event.timeUtc.replace('2000-01-02', '2001-02-03');
    event.proof = sha('unit-only evidence ' + event.seq);
    for (const gate of [event.gate, event.postGate]) {
      for (const key of ['instance', 'example']) if (gate?.[key]) gate[key] = sha(gate[key]).slice(0, 16);
    }
  }
  return rows;
}

test('physical format can be internally consistent but never grants or verifies device access', () => {
  const ok = check(shape());
  assert.equal(ok.status, 'physical-record-consistent');
  assert.equal(exitCode(ok), 0);
  noClaims(ok);
  for (const name of ['entries-only', 'screen-off', 'locked', 'other-app', 'lost-before-save',
    'replaced-example', 'previous-version', 'read-rejected', 'save-conflict']) {
    const result = check(shape(decode(sample(name))));
    noClaims(result);
    assert.equal(exitCode(result), ['save-conflict', 'read-rejected'].includes(name) ? 3 : 2);
  }
  for (let i = 1; i <= 17; ++i) assert.equal(exitCode(check(shape(at(i)))), 2);
});

test('relabelling or replaying the wrong source, date, session or evidence digest is rejected', () => {
  const fake = full();
  fake[0].origin = 'physical-tablet';
  reject(fake);
  for (const [field, value] of [
    ['proof', BUILD.inputCheckSha256], ['proof', BUILD.sourceSha256], ['proof', BUILD.apkSha256],
    ['proof', BUILD.signerSha256], ['proof', EDITED], ['proof', ORIGINAL], ['proof', shape()[1].proof],
    ['proof', '0'.repeat(64)], ['proof', 'fixture-014-7'], ['source', 'fixture'], ['source', 'package-check'],
    ['run', 'fixture-014'], ['timeUtc', full()[7].timeUtc], ['timeUtc', shape()[6].timeUtc],
    ['timeUtc', '2001-02-30T00:00:07.000Z'], ['timeUtc', 'bad'], ['seq', 1], ['step', 'pick'],
  ]) {
    const rows = shape();
    rows[7][field] = value;
    reject(rows);
  }
  for (const index of [1, 2, 4, 14, 18]) {
    const rows = shape();
    rows[index].source = 'ui-automator';
    if (index < 3) reject(rows);
    else assert.equal(check(rows).status, 'physical-record-consistent');
  }
  const rows = shape();
  for (const event of rows.slice(1)) {
    for (const gate of [event.gate, event.postGate]) if (gate) gate.example = gate.instance;
  }
  reject(rows);
});

test('all outer, gate, operation and observation fields are mandatory without extras', () => {
  for (let i = 0; i <= STEPS.length; ++i) {
    const row = full()[i];
    for (const field of [null, 'candidate', 'gate', 'operation', 'postGate', 'observation']) {
      const value = field === null ? row : row[field];
      if (!value) continue;
      for (const key of [...Object.keys(value), 'permissionGranted']) {
        const rows = full();
        const target = field === null ? rows[i] : rows[i][field];
        if (key === 'permissionGranted') target[key] = true;
        else delete target[key];
        reject(rows);
      }
    }
  }
});

test('skip, blind coordinate input, privileged action or an unreported transition is rejected', () => {
  for (let i = 1; i < 18; i++) {
    const rows = full();
    rows.splice(i, 1);
    reject(rows);
  }
  for (const [row, key, value] of [[0, 'scope', 'user-project'], [0, 'privilegedInput', true],
    [8, 'state', 'skipped'], [9, 'operation', { kind: 'tap', x: 50, y: 50 }],
    [14, 'operation', null], [17, 'operation', { kind: 'grant' }]]) {
    const rows = full();
    rows[row][key] = value;
    reject(rows);
  }
});

test('canonical byte framing and bounded streaming never echo private details', async () => {
  const b = sample('complete'), text = b.toString();
  const result = await run([...b].map(v => Buffer.of(v)));
  assert.equal(result.code, 2);
  const insertion = text.replace('"seq":1,', '"seq":1,"seq":1,');
  for (const bytes of [Buffer.alloc(0), Buffer.alloc(65537), b.subarray(0, -1),
    Buffer.concat([Buffer.from([0xef, 0xbb, 0xbf]), b]), Buffer.concat([Buffer.from([0xff]), b]),
    Buffer.from(insertion), Buffer.from(text + '{}\n'), Buffer.from(text.replaceAll('\n', '\r\n')),
    Buffer.from(text.replace('TX014CHECK', 'sensitive-detail')), Buffer.from('{"x":"sensitive-detail"}\n')]) {
    const invalid = await run([bytes]);
    assert.equal(invalid.code, 1);
    assert.doesNotMatch(JSON.stringify(invalid), /sensitive-detail/);
  }
  const blocked = await run((async function* () { throw new Error('sensitive-detail'); })());
  assert.deepEqual(blocked, { code: 1, result: { status: 'invalid', reason: 'invalid-input' } });
});
