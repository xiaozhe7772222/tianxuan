import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import {
  boundaries, loadSnapshot, panelFields, receiptFields, runtimeInventory, verifyRows,
} from './verify_runtime_projection.mjs';

// This branch contains the Rust source, not the Flutter package or device
// record. The separate CLI invocation checks the three historical snapshots.
const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const auditDoc = read('./RUNTIME_PROJECTION.zh-CN.md');
const REQUEST = 'src/read_only_request.rs';
const PROBE = 'src/chroot_probe.rs';
const FIXTURE = 'tests/fixtures/chroot-read-v1.ndjson';
const rust = Object.fromEntries([REQUEST, PROBE, FIXTURE].map(name =>
  [name, read('../rust/runtime-core/' + name)]));
const runtime = runtimeInventory(rust);
const policy = boundaries(runtime);

test('all 175 keys are present with separate authority, display and direct-device boundaries', () => {
  assert.equal(verifyRows(auditDoc, policy), 175);
  const counts = new Map();
  for (const rule of policy.values()) counts.set(rule, (counts.get(rule) ?? 0) + 1);
  assert.deepEqual(counts, new Map([
    ['宿主另证', 17], ['展示语义', 18], ['不直投', 120], ['仅直接基线', 20],
  ]));
  for (const field of runtime.Observed) {
    assert.equal(policy.get('Observed.' + field), '不直投');
    assert.equal(policy.get('Direct.' + field), '仅直接基线');
  }
  for (const name of ['root', 'shizuku', 'chroot', 'proot', 'projectRead', 'projectWrite', 'pty']) {
    assert.equal(policy.get('RuntimeCapability.' + name), '宿主另证');
  }
});

test('every individual row is required exactly once and rejects implicit promotion', () => {
  const rows = auditDoc.split('\n').filter(line => line.startsWith('| \x60'));
  assert.equal(rows.length, 175);
  for (const row of rows) {
    assert.throws(() => verifyRows(auditDoc.replace(row, ''), policy), /missing audit key/);
    assert.throws(() => verifyRows(auditDoc + '\n' + row, policy), /duplicate audit key/);
    const altered = row.replace(/^(.*?\x60 \| )[^|]* \|/, '$1直接赋值 |');
    assert.throws(() => verifyRows(auditDoc.replace(row, altered), policy), /wrong projection boundary/);
  }
});

test('unknown keys, malformed rows and empty explanations cannot hide extra assignments', () => {
  for (const line of [
    '| \x60RuntimeEvidence.command\x60 | 不直投 | 额外字段 |',
    '  | \x60RuntimeEvidence.checks\x60 | 宿主另证 | 重复 |',
    '| \x60RuntimeEvidence.checks\x60 | 宿主另证 |    |',
    '| RuntimeEvidence.checks | 宿主另证 | 缺少键标记 |',
  ]) assert.throws(() => verifyRows(auditDoc + '\n' + line, policy), /unrecognized|malformed/);
});

test('all 17 synthetic receipts remain scoped to the named metadata read', () => {
  assert.equal(runtime.Receipt.length, 16);
  assert.equal(runtime.Outcome.length, 17);
  assert.deepEqual(runtime.Outcome.filter(k => !k.includes('.')), ['supported']);
  assert.equal(runtime.Outcome.filter(k => k.startsWith('missing.')).length, 4);
  assert.equal(runtime.Outcome.filter(k => k.startsWith('denied.')).length, 12);
  assert.equal(policy.get('Receipt.verifiedBackend'), '不直投');
  assert.equal(policy.get('Outcome.denied.not_authorized'), '不直投');
  assert.equal(policy.get('Coverage.AllNamedFields'), '不直投');
  assert.equal(policy.get('Origin.Application'), '不直投');
});

function editReceipt(i, change) {
  const rows = rust[FIXTURE].trimEnd().split('\n');
  const value = JSON.parse(rows[i]);
  change(value);
  rows[i] = JSON.stringify(value);
  return rows.join('\n') + '\n';
}

test('wrong capability, missing reason, hidden app claims and identity disclosure fail closed', () => {
  const verify = text => receiptFields(rust[PROBE], text);
  for (let i = 0; i < 17; i++) {
    assert.throws(() => verify(editReceipt(i, r => { r.capability = 'projectRead'; })), /scope/);
    assert.throws(() => verify(editReceipt(i, r => { r.appAuthorized = true; })), /field drift/);
    assert.throws(() => verify(editReceipt(i, r => { delete r.reason; })), /field drift/);
    if (i === 0) continue;
    assert.throws(() => verify(editReceipt(i, r => { r.verifiedBackend = 'chroot'; })), /disclosure/);
    assert.throws(() => verify(editReceipt(i, r => { r.identity = {}; })), /disclosure/);
  }
  assert.throws(() => verify(editReceipt(0, r => { r.verifiedBackend = 'chroot'; })), /support/);
  assert.throws(() => verify(editReceipt(0, r => { r.identity.release.path = '/synthetic'; })), /field drift/);
});

test('omitted, duplicated, malformed and mismatched outcomes are detected', () => {
  const verify = text => receiptFields(rust[PROBE], text);
  const input = rust[FIXTURE];
  assert.throws(() => verify(input.trimEnd()), /newline/);
  assert.throws(() => verify(input.slice(input.indexOf('\n') + 1)), /count/);
  assert.throws(() => verify(input.replace('{"schema"', '{"schema":"added","schema"')), /encoding/);
  assert.throws(() => verify(input.replace('"schema"', 'broken')), /JSON/);
  assert.throws(() => verify(editReceipt(2, r => { r.reason = 'registration'; })), /field drift/);
  assert.throws(() => verify(editReceipt(1, r => { r.status = 'denied'; })), /field drift/);
});

test('all nineteen observed keys correspond one-to-one to Field; no automatic app conversion', () => {
  assert.equal(runtime.Observed.length, 19);
  for (const key of runtime.Observed) {
    const start = rust[REQUEST].indexOf("pub struct Observed<'a> {");
    assert.ok(start >= 0);
    const altered = rust[REQUEST].slice(0, start) +
      rust[REQUEST].slice(start).replace('pub ' + key + ':', 'pub different_' + key + ':');
    assert.throws(() => runtimeInventory({ ...rust, [REQUEST]: altered }), /Field \/ Observed/);
  }
  // This name occurs in both Request and Observed. A request-only drift
  // changes a distinct policy row even when the observation schema still fits.
  const requestOnly = rust[REQUEST].replace('pub interactive: bool,', 'pub interactive_mode: bool,');
  const renamed = runtimeInventory({ ...rust, [REQUEST]: requestOnly });
  assert.throws(() => verifyRows(auditDoc, boundaries(renamed)), /unrecognized audit key/);
  const added = rust[REQUEST].replace('    OriginMismatch,', '    AddedReason,\n    OriginMismatch,');
  assert.throws(() => runtimeInventory({ ...rust, [REQUEST]: added }), /Rejection/);
});

// Minimal lexical declarations only. No UI code is copied or executed here.
const panel = [
  'final class RuntimeEvidence {',
  '  final HostPrivilege? preferredPrivilege;',
  '  final HostPrivilege? effectivePrivilege;',
  '  final PrivilegeStatus privilegeStatus;',
  '  final WorkspaceBackend? reportedBackend;',
  '  final DateTime? observedAt;',
  '  final bool expired;',
  '  final Map<RuntimeCapability, CapabilityState> checks;',
  '}',
  'enum HostPrivilege {\n  application(),\n  shizuku(),\n  root();\n}',
  'enum PrivilegeStatus {\n  notChecked,\n  checking,\n  active,\n  degraded,\n  unavailable,\n  failed,\n}',
  'enum WorkspaceBackend {\n  chroot(),\n  proot();\n}',
  'enum RuntimeCapability {\n  root(),\n  shizuku(),\n  chroot(),\n  proot(),\n  projectRead(),\n  projectWrite(),\n  pty();\n}',
  'enum CapabilityState {\n  notChecked(),\n  checking(),\n  passed(),\n  denied(),\n  unavailable(),\n  failed(),\n  expired();\n}',
].join('\n');

const binding = [
  'final class IdeRuntimeStatus {',
  '  final WorkspaceController owner;',
  '  final ValueListenable<RuntimeEvidence?> evidence;',
  '  final Future<void> Function()? requestRefresh;',
  '}',
].join('\n');

test('typed panel and binding declarations fail on extra, omitted or renamed fields and statuses', () => {
  const ui = panelFields(panel, binding);
  assert.equal(Object.values(ui).flat().length, 35);
  assert.throws(() => panelFields(panel + '\n' + panel, binding), /repeated/);
  for (const [from, to] of [
    ['  final bool expired;', '  final bool expired;\n  final bool chrootReady;'],
    ['reportedBackend;', 'selectedBackend;'],
    ['  root(),', '  granted(),'],
    ['  checking,\n', ''],
    ['  passed(),', '  ready(),'],
    ['  projectWrite(),\n', ''],
    ['  proot();', '  guest();'],
  ]) assert.throws(() => panelFields(panel.replace(from, to), binding), /field drift/);
  for (const key of ui.IdeRuntimeStatus) {
    assert.throws(() => panelFields(panel, binding.replace(key + ';', 'renamed;')), /field drift/);
  }
});

test('the snapshot loader rejects unknown source sets and fails without exposing host paths', () => {
  assert.throws(() => loadSnapshot('toString', '.'), /unknown snapshot group/);
  const root = fileURLToPath(new URL('./verify_runtime_projection.test.mjs', import.meta.url));
  assert.throws(() => loadSnapshot('tablet', root), error =>
    error.message.includes('missing or unsafe') && !error.message.includes(root));
});
