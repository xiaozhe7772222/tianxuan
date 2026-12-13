import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { inspect, exitCode, run } from './verify.mjs';
import { APP, BUILD, EDITED, ORIGINAL, STEPS, STOP_GATES } from './contract.mjs';

const load = name => readFileSync(new URL('./fixtures/' + name + '.ndjson', import.meta.url));
const decode = bytes => bytes.toString().trimEnd().split('\n').map(line => JSON.parse(line));
const encode = rows => Buffer.from(rows.map(row => JSON.stringify(row)).join('\n') + '\n');
const full = () => decode(load('complete'));
const read = rows => inspect(encode(rows));
const part = n => read(full().slice(0, n + 1));
const reject = rows => assert.throws(() => read(rows));
const sha = value => createHash('sha256').update(value).digest('hex');
const where = (rows, step) => rows.find(row => row.step === step);

test('target matches the 0.1.3 build record, not a version inferred from file length', () => {
  const url = new URL('../../build-evidence/ide-preview-5edcdc0/apk-checks.json', import.meta.url);
  const bytes = readFileSync(url);
  const apk = JSON.parse(bytes);
  assert.equal(BUILD.apkSha256, apk.apkSha256);
  assert.equal(BUILD.signerSha256, apk.signerCertificateSha256);
  assert.equal(BUILD.commit, apk.sourceCommit);
  assert.equal(BUILD.versionName, '0.1.3');
  assert.equal(BUILD.versionCode, 4);
  assert.ok(apk.packageBadging[0].startsWith("package: name='" + APP + "' versionCode='4' versionName='0.1.3' "));
  assert.equal(ORIGINAL, '98508debcb625d0e943e4b3fb672de42361af991c7d999cc8ec4663102bcdb42');
  assert.equal(EDITED, 'f8ad50176e179ac4da5a5fd964b0042de12e3099d157cb526d3dd717251d21b8');
});

test('static data never proves installation or permits an appended UI event', () => {
  const rows = decode(load('static-only'));
  const result = read(rows);
  assert.equal(result.status, 'static-only');
  assert.equal(result.completedSteps, 0);
  assert.equal(result.coverageInRecord.installedIdentityMatched, false);
  assert.equal(result.coverageInRecord.targetForegroundObserved, false);
  assert.equal(exitCode(result), 2);
  reject([...rows, full()[1]]);
  for (const key of Object.keys(BUILD)) {
    const changed = structuredClone(rows);
    delete changed[0].candidate[key];
    reject(changed);
  }
});

test('all pinned candidate fields are mandatory even when installed data is changed to match', () => {
  const wrong = {
    commit: '6140ce3309bfcc20ec9027d4497aacad75346d90', package: 'other',
    versionName: '0.1.2', versionCode: 3, apkSha256: sha('other apk'), signerSha256: sha('other signer'),
  };
  for (const [key, value] of Object.entries(wrong)) {
    const rows = full();
    rows[0].candidate[key] = value;
    if (key !== 'commit') rows[1].observation[key] = value;
    reject(rows);
  }
});

test('screen off, keyguard, and another app are distinct no-input terminal outcomes', () => {
  for (const name of ['screen-off', 'locked', 'other-app']) {
    const rows = decode(load(name));
    const result = read(rows);
    assert.equal(result.origin, 'synthetic');
    assert.equal(result.state, 'blocked');
    assert.equal(result.reason, name);
    assert.equal(result.inputEventsInRecord, 0);
    assert.equal(result.completedSteps, 0);
    assert.equal(exitCode(result), 2);
    reject([...rows, full()[2]]);
    rows[1].operation = { kind: 'tap', control: 'quick' };
    reject(rows);
  }
});

test('all 11 stop conditions at all 15 positions reject input, successful claims, and continuation', () => {
  assert.equal(Object.keys(STOP_GATES).length, 11);
  assert.equal(STEPS.length, 15);
  for (const [why, gate] of Object.entries(STOP_GATES)) {
    for (let i = 1; i <= STEPS.length; ++i) {
      const rows = full().slice(0, i + 1);
      const current = rows[i];
      const attempted = current.operation ?? { kind: 'wake' };
      current.gate = gate;
      reject(rows);
      Object.assign(current, { state: 'stop', postGate: null, observation: null, operation: null });
      const result = read(rows);
      assert.equal(result.reason, why);
      assert.equal(result.completedSteps, i - 1);
      assert.equal(result.inputEventsInRecord, Math.max(0, i - 4));
      if (i < STEPS.length) reject([...rows, full()[i + 1]]);
      current.operation = attempted;
      reject(rows);
    }
  }
});

test('exact installed identity is independent from the static candidate and is not inherited', () => {
  assert.equal(inspect(load('previous-version')).reason, 'wrong-version');
  const mismatch = [
    ['versionName', '0.1.1', 'wrong-version'], ['versionCode', 3, 'wrong-version'],
    ['signerSha256', sha('not the same'), 'wrong-signer'],
    ['apkSha256', '0b2d6c7799563a13e3c0ba4eae07ff09541dfb6db2bc29456e6602f6927cd6c6', 'wrong-apk'],
  ];
  for (const [key, value, reason] of mismatch) {
    const rows = full().slice(0, 2);
    const installed = rows[1].observation;
    installed[key] = value;
    assert.equal(read(rows).reason, reason);
    reject([...rows, full()[2]]);
    installed[key] = null;
    assert.equal(read(rows).reason, 'identity-unavailable');
    delete installed[key];
    reject(rows);
  }
  const rows = full().slice(0, 2);
  rows[1].observation = null;
  assert.equal(read(rows).reason, 'identity-unavailable');
});

test('matching the installed package is not proof of foreground, controls or actions', () => {
  const installed = part(1).coverageInRecord;
  assert.equal(installed.installedIdentityMatched, true);
  assert.equal(installed.targetForegroundObserved, false);
  assert.equal(part(2).coverageInRecord.targetForegroundObserved, true);
  assert.equal(part(2).coverageInRecord.quickOpen, 'not-observed');
  const entries = inspect(load('entries-only'));
  assert.equal(entries.inputEventsInRecord, 0);
  assert.equal(entries.coverageInRecord.runtime, 'entry-only');
  assert.equal(entries.coverageInRecord.quickOpen, 'entry-only');
  assert.equal(entries.firstUnconfirmed, 'runtime');
});

test('no-report runtime dialog needs the three exact strings, no rows, no refresh, and no prompt', () => {
  assert.equal(part(4).coverageInRecord.runtime, 'read-only-no-report');
  for (const [key, value] of Object.entries({
    title: '运行环境', host: '未检测', notice: '', metrics: 7, refreshControl: true, grantPrompt: true,
    close: '返回', backend: 'chroot',
  })) {
    const rows = full();
    where(rows, 'runtime').observation[key] = value;
    reject(rows);
  }
});

test('finder requires the unique filtered file and matching editor, not an entry or a dialog', () => {
  for (const [count, state] of [[5, 'entry-only'], [6, 'dialog-only'], [7, 'filtered'], [8, 'opened-readme']]) {
    assert.equal(part(count).coverageInRecord.quickOpen, state);
  }
  for (const [step, field, value] of [
    ['finder', 'root', 'src'], ['filter', 'query', ''], ['filter', 'rows', ['README.md，已打开']],
    ['filter', 'selected', 'src'], ['pick', 'tabs', 2], ['pick', 'finderVisible', true],
    ['pick', 'textSha256', EDITED], ['focus', 'selectionStart', 0],
  ]) {
    const rows = full();
    where(rows, step).observation[field] = value;
    reject(rows);
  }
});

test('draft, comparison, save indicator, close and new read have distinct progress states', () => {
  assert.equal(part(10).coverageInRecord.draft, 'edited-only');
  assert.equal(part(11).coverageInRecord.draft, 'local-comparison');
  assert.equal(part(12).coverageInRecord.save, 'not-observed');
  assert.equal(part(13).coverageInRecord.save, 'saved-indicator-only');
  assert.equal(part(14).coverageInRecord.save, 'closed-not-reread');
  const end = part(15);
  assert.equal(end.coverageInRecord.save, 'closed-reopened-and-read');
  assert.equal(end.inputEventsInRecord, 12);
  assert.equal(end.state, 'sequence-complete');
  assert.equal(end.status, 'synthetic-only');
  assert.equal(exitCode(end), 2);
  assert.equal(end.independentlyVerifiedDevice, false);
  assert.equal(end.fullParity, false);
});

test('a Git view, marker-only check, duplicate marker, stale editor or skipped close cannot count', () => {
  for (const [step, field, value] of [
    ['append', 'markerOccurrences', 0], ['compare', 'caption', 'Git'], ['compare', 'added', 2],
    ['compare', 'removed', 1], ['compare', 'newLine', 3], ['compare', 'inserted', 'unrelated'],
    ['editor', 'dirty', false], ['save', 'saving', true], ['save', 'errorVisible', true],
    ['close', 'savePrompt', true], ['close', 'tabs', 1], ['reopen', 'textSha256', ORIGINAL],
    ['reopen', 'markerOccurrences', 2], ['reopen', 'saveEnabled', true], ['reopen', 'file', 'src/main.rs'],
  ]) {
    const rows = full();
    where(rows, step).observation[field] = value;
    reject(rows);
  }
  const skipped = full();
  skipped.splice(14, 1);
  reject(skipped);
});


test('each event member, gate, operation and observation field is required in the full trace', () => {
  for (let i = 1; i <= STEPS.length; ++i) {
    const event = full()[i];
    for (const key of Object.keys(event)) {
      const rows = full();
      delete rows[i][key];
      reject(rows);
    }
    for (const field of ['gate', 'operation', 'postGate', 'observation']) {
      for (const key of Object.keys(event[field] ?? {})) {
        const rows = full();
        delete rows[i][field][key];
        reject(rows);
      }
    }
  }
});

test('changing the visible process is a terminal stop, including after a successful save', () => {
  const rows = full();
  const end = rows.at(-1);
  end.gate.instance = 'restarted-fixture';
  reject(rows);
  Object.assign(end, { operation: null, state: 'stop', postGate: null, observation: null });
  const result = read(rows);
  assert.equal(result.reason, 'process-changed');
  assert.equal(result.coverageInRecord.save, 'closed-not-reread');
});

test('no blind coordinate, background input, unknown actor or mixed session can be recorded', () => {
  for (const [field, value] of [['run', 'other-run'], ['source', 'flutter-integration'],
    ['gate', null], ['operation', { kind: 'tap', x: 150, y: 200 }], ['state', 'skipped']]) {
    const rows = full();
    where(rows, 'compare')[field] = value;
    reject(rows);
  }
  for (const [key, value] of [['interactive', false], ['locked', true], ['foreground', 'other'],
    ['hierarchy', 'other'], ['matches', 0], ['matches', 2], ['matches', 'many']]) {
    const rows = full();
    where(rows, 'save').gate[key] = value;
    reject(rows);
  }
});

// Memory-only shape tests. These mock proof identifiers are not tablet evidence.
function mockPhysicalShape() {
  const [header, ...events] = full();
  header.origin = 'physical-tablet';
  header.run = sha('example run').slice(0, 32);
  for (const e of events) {
    e.run = header.run;
    e.timeUtc = e.timeUtc.replace('2000-01-01', '2001-01-01');
    e.proof = sha('unit-test-only-' + e.seq);
    e.source = e.step === 'installed' ? 'package-check' :
      e.step === 'foreground' ? 'device-state' : 'manual';
    if (e.gate) e.gate.instance = sha('example process').slice(0, 16);
    if (e.postGate) e.postGate.instance = e.gate.instance;
  }
  return [header, ...events];
}

test('relabelling a fixture or reusing proof cannot create a consistent physical report', () => {
  const changed = full();
  changed[0].origin = 'physical-tablet';
  reject(changed);
  const rows = mockPhysicalShape();
  const ok = read(rows);
  assert.equal(ok.status, 'physical-record-consistent');
  assert.equal(exitCode(ok), 0);
  assert.equal(ok.independentlyVerifiedDevice, false);
  assert.equal(ok.fullParity, false);
  assert.equal(exitCode(read(rows.slice(0, 4))), 2);
  for (const field of ['run', 'proof', 'source', 'timeUtc']) {
    const mixed = mockPhysicalShape();
    mixed[6][field] = full()[6][field];
    reject(mixed);
  }
  for (const value of [rows[1].proof, BUILD.signerSha256, BUILD.apkSha256, EDITED, ORIGINAL, '0'.repeat(64)]) {
    const mixed = mockPhysicalShape();
    mixed[3].proof = value;
    reject(mixed);
  }
});

test('a reported failed action cannot produce an observation or allow subsequent input', () => {
  const rows = mockPhysicalShape();
  Object.assign(rows[7], { state: 'failed', postGate: null, observation: { reason: 'target-lost' } });
  reject(rows);
  const stopped = read(rows.slice(0, 8));
  assert.equal(stopped.state, 'failure-recorded');
  assert.equal(exitCode(stopped), 3);
  assert.equal(stopped.firstUnconfirmed, 'filter');
  assert.equal(stopped.coverageInRecord.quickOpen, 'dialog-only');
  rows[7].observation = { reason: 'arbitrary-private-detail' };
  reject(rows.slice(0, 8));
});

test('an unknown lock state stops without accepting more actions or inheriting a prior session', () => {
  const rows = mockPhysicalShape().slice(0, 10);
  Object.assign(rows.at(-1), {
    gate: STOP_GATES['lock-unknown'], state: 'stop', postGate: null, source: 'device-state', operation: null, observation: null,
  });
  const result = read(rows);
  assert.equal(result.reason, 'lock-unknown');
  assert.equal(result.inputEventsInRecord, 5);
  assert.equal(result.coverageInRecord.draft, 'not-observed');
  assert.equal(exitCode(result), 2);
  reject([...rows, ...mockPhysicalShape().slice(10)]);
});

test('strict UTC, event order, physical prechecks and envelope fields are enforced', () => {
  for (const field of Object.keys(full()[0])) {
    const rows = full();
    delete rows[0][field];
    reject(rows);
  }
  for (const value of ['2000-02-30T00:00:00.000Z', '2000-01-01', full()[1].timeUtc, full()[3].timeUtc, full()[5].timeUtc]) {
    const rows = full();
    rows[4].timeUtc = value;
    reject(rows);
  }
  for (const key of ['seq', 'step', 'proof']) {
    const rows = full();
    rows[4][key] = rows[3][key];
    reject(rows);
  }
  for (const [index, key, value] of [
    [0, 'privilegedInput', true], [0, 'scope', 'production'], [0, 'raw', 'private'],
    [1, 'install', true], [4, 'permission', true],
  ]) {
    const rows = full();
    rows[index][key] = value;
    reject(rows);
  }
  for (const field of ['model', 'sdk', 'abi', 'pageBytes']) {
    const rows = full();
    rows[2].observation[field] = null;
    reject(rows);
  }
});

test('the byte parser rejects duplicate keys, BOM, invalid UTF-8, CRLF and extra records', () => {
  const raw = load('complete');
  const text = raw.toString();
  for (const bad of [raw.subarray(0, -1), Buffer.from(text.replaceAll('\n', '\r\n')),
    Buffer.from(text.replace('"seq":1,', '"seq":1,"seq":1,')), Buffer.concat([Buffer.from([0xef,0xbb,0xbf]), raw]),
    Buffer.concat([Buffer.from([0xff]), raw]), Buffer.from(text + '\n'), Buffer.from(text + '{}\n'),
    Buffer.from(text.replace('{"seq"', '{ "seq"')), Buffer.alloc(0), Buffer.alloc(65537)]) {
    assert.throws(() => inspect(bad));
  }
});

test('streaming counts bytes, handles split Unicode, and never echoes private input or exceptions', async () => {
  const bytes = load('complete');
  const output = await run([...bytes].map(value => Buffer.of(value)));
  assert.equal(output.code, 2);
  assert.equal(output.result.status, 'synthetic-only');
  const huge = await run([Buffer.alloc(65536), Buffer.of(1)]);
  assert.deepEqual(huge, { code: 1, result: { status: 'invalid', reason: 'size' } });
  const inputs = [
    ['{"bad":"private-detail"'],
    [Buffer.from(load('complete').toString().replace('TX013CHECK', 'private-detail'))],
    (async function* () { throw new Error('private-detail'); })(),
  ];
  for (const stream of inputs) {
    const rejected = await run(stream);
    assert.equal(rejected.code, 1);
    assert.doesNotMatch(JSON.stringify(rejected), /private-detail/);
  }
});

test('post-input evidence must still belong to the same foreground instance at all 12 actions', () => {
  for (const i of [1, 2, 3]) {
    const rows = full();
    rows[i].postGate = rows[4].gate;
    reject(rows);
  }
  for (let i = 4; i <= STEPS.length; ++i) {
    const rows = full().slice(0, i + 1);
    const row = rows[i];
    for (const gate of [null, ...Object.values(STOP_GATES), { ...row.gate, instance: 'restarted-fixture' }]) {
      row.postGate = gate;
      reject(rows);
    }
    Object.assign(row, { state: 'failed', postGate: null, observation: { reason: 'target-lost' } });
    const result = read(rows);
    assert.equal(result.state, 'failure-recorded');
    assert.equal(result.completedSteps, i - 1);
    assert.equal(result.inputEventsInRecord, i - 3);
    assert.equal(exitCode(result), 2); // even a failure is synthetic here
  }
});

test('sources, proof and clock cannot be copied across physical and fixture scopes', () => {
  const rows = mockPhysicalShape();
  for (const e of rows.slice(1)) {
    for (const source of ['package-check', 'device-state', 'manual', 'ui-automator', 'fixture', 'widget-test']) {
      const trace = structuredClone(rows);
      trace[e.seq].source = source;
      const valid = e.seq === 1 ? source === 'package-check' : e.seq === 2 ? source === 'device-state' :
        ['manual', 'ui-automator'].includes(source);
      if (valid) assert.equal(read(trace).status, 'physical-record-consistent');
      else reject(trace);
    }
  }
  const fixture = full();
  for (const e of rows.slice(1)) e.timeUtc = fixture[e.seq].timeUtc;
  reject(rows);
  const regress = mockPhysicalShape();
  regress[6].timeUtc = regress[5].timeUtc;
  reject(regress);
});

test('only redacted foreign or unknown package identity can be recorded', () => {
  for (const pkg of ['other', null]) {
    const rows = full().slice(0, 2);
    rows[1].observation.package = pkg;
    reject(rows);
    const record = { package: pkg, versionName: null, versionCode: null, apkSha256: null, signerSha256: null };
    rows[1].observation = record;
    const result = read(rows);
    assert.equal(result.reason, pkg === null ? 'identity-unavailable' : 'other-package');
    assert.equal(result.completedSteps, 0);
    for (const key of Object.keys(record)) {
      const leaked = structuredClone(rows);
      leaked[1].observation[key] = key === 'package' ? 'other.private.name' : full()[1].observation[key];
      reject(leaked);
    }
    reject([...rows, full()[2]]);
  }
});

test('a device-origin stop must be a no-input device-state record, even before package check', () => {
  for (const [reason, gate] of Object.entries(STOP_GATES)) {
    const rows = mockPhysicalShape().slice(0, 2);
    Object.assign(rows[1], { state: 'stop', gate, observation: null });
    reject(rows);
    rows[1].source = 'device-state';
    const result = read(rows);
    assert.equal(result.status, 'blocked');
    assert.equal(result.reason, reason);
    assert.equal(result.inputEventsInRecord, 0);
    assert.equal(result.coverageInRecord.installedIdentityMatched, false);
    assert.equal(exitCode(result), 2);
  }
});

test('failure reasons and attempted controls are checked at every step without granting coverage', () => {
  for (let i = 1; i <= STEPS.length; ++i) {
    for (const reason of ['unexpected-result', 'target-lost', 'crash', 'unreadable', 'unexpected-prompt']) {
      const rows = mockPhysicalShape().slice(0, i + 1);
      const last = rows.at(-1);
      Object.assign(last, { postGate: null, state: 'failed', observation: { reason } });
      const result = read(rows);
      assert.equal(result.status, 'failure-recorded');
      assert.equal(exitCode(result), 3);
      assert.equal(result.firstUnconfirmed, last.step);
      assert.equal(result.completedSteps, i - 1);
      assert.equal(result.inputEventsInRecord, Math.max(0, i - 3));
      if (i < STEPS.length) reject([...rows, mockPhysicalShape()[i + 1]]);
      last.operation = { kind: 'tap', control: 'other' };
      reject(rows);
    }
  }
});
