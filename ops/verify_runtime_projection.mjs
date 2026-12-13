#!/usr/bin/env node
// Historical, offline cross-check only. Never execute Dart, Rust or project scripts.
// This is not the application adapter, a receipt verifier or a device attestation.
import { createHash } from 'node:crypto';
import { lstatSync, readFileSync, realpathSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const SOURCES = {
  rust: {
    'src/chroot_probe.rs': 'cbcc72b88649442666fb8fa1c9e5ae19656f7d5f',
    'src/chroot_probe/receipt.rs': 'de32b41bb81856e00b1a5e22afb7c491ccb0ff0e',
    'tests/fixtures/chroot-read-v1.ndjson': 'c3aa5933ba5a2a949555407f2a60bb14dec3dabc',
    'src/read_only_request.rs': '435e707f6d5b400468e2271269698a24d8f4f5f5',
    'tests/read_only_request.rs': 'da722c2dc38ffaa46a0a6212fa5899bf6f94365a',
    'REGISTERED_CHROOT_READ.zh-CN.md': '83153bca3469396edfb9cd223b2475baaf24b3ca',
    'READ_ONLY_REQUEST.zh-CN.md': '68f0cfaa94b32348a51177ba233e2c6ab2d0f1a7',
  },
  flutter: {
    'lib/tianxuan_flutter_ui.dart': 'b9f68672c788b847c0cc12bf29821b4db2fc7393',
    'lib/src/ide_shell.dart': '73e63b6fa39caafb62cf1b9643cd1eb2821cb635',
    'lib/src/runtime_capabilities.dart': 'e252dafd7e9437bd69ac2a300a635ec798b92763',
    'lib/src/runtime_status.dart': '2c6f92f6f65ddff47bbc702da0bdaaf5b07e332e',
    'test/runtime_capabilities_test.dart': 'cb929110822fb8a6adba6797497e20230e8ff7da',
    'test/runtime_status_test.dart': '5366b54172cf3d1843528c494fca8e1809c9723d',
    'docs/runtime-evidence.md': 'a6895329f1e23c5a5139a6c4376054344bc8a439',
  },
  tablet: {
    'TABLET_0.1.1_AND_CHROOT.zh-CN.md': 'd0dc9f1a48dd3a47e28e40c211c22d91080cd185',
  },
};

function check(ok, reason) {
  if (!ok) throw new Error(reason);
}

// Only use named files from clean local snapshots. Diagnostics deliberately
// contain fixed source names, not absolute paths or supplied file contents.
export function loadSnapshot(group, root) {
  check(Object.hasOwn(SOURCES, group), 'unknown snapshot group');
  const files = {};
  for (const [name, expected] of Object.entries(SOURCES[group])) {
    let bytes;
    try {
      check(lstatSync(root).isDirectory(), 'not a directory');
      let dir = realpathSync(root);
      const parts = name.split('/');
      for (const component of parts.slice(0, -1)) {
        dir = join(dir, component);
        check(lstatSync(dir).isDirectory(), 'not a directory');
      }
      const path = join(dir, parts.at(-1));
      const meta = lstatSync(path);
      check(meta.isFile() && meta.size <= 256 * 1024, 'not a bounded file');
      bytes = readFileSync(path);
    } catch {
      throw new Error('missing or unsafe snapshot file: ' + name);
    }
    const actual = createHash('sha1').update('blob ' + bytes.length + '\0').update(bytes).digest('hex');
    check(actual === expected, 'snapshot drift: ' + name);
    files[name] = bytes.toString('utf8');
  }
  return files;
}

// Bounded lexical recognition for these pinned layouts only, not a general
// parser. The anchors, order, counts and source blob checks are all required.
function body(text, declaration) {
  const start = text.indexOf(declaration);
  check(start >= 0 && start === text.lastIndexOf(declaration), 'missing or repeated: ' + declaration);
  const end = text.indexOf('\n}', start);
  check(end >= 0, 'unterminated: ' + declaration);
  return text.slice(start + declaration.length, end);
}

function names(text, pattern) {
  return [...text.matchAll(pattern)].map(match => match[1]);
}

function sized(list, name, count) {
  check(list.length === count && new Set(list).size === count, 'declaration drift: ' + name);
  return list;
}

function same(actual, expected, name) {
  check(JSON.stringify(actual) === JSON.stringify(expected), 'field drift: ' + name);
}

const UI_FIELDS = {
  RuntimeEvidence: 'preferredPrivilege effectivePrivilege privilegeStatus reportedBackend observedAt expired checks',
  IdeRuntimeStatus: 'owner evidence requestRefresh',
  HostPrivilege: 'application shizuku root',
  PrivilegeStatus: 'notChecked checking active degraded unavailable failed',
  WorkspaceBackend: 'chroot proot',
  RuntimeCapability: 'root shizuku chroot proot projectRead projectWrite pty',
  CapabilityState: 'notChecked checking passed denied unavailable failed expired',
};

export function panelFields(panel, binding) {
  const result = {};
  for (const [name, expected] of Object.entries(UI_FIELDS)) {
    const data = name === 'RuntimeEvidence' || name === 'IdeRuntimeStatus';
    const source = name === 'IdeRuntimeStatus' ? binding : panel;
    const block = body(source, (data ? 'final class ' : 'enum ') + name + ' {');
    result[name] = data
      ? names(block, /^  final [^\n;]+ (\w+);$/gm)
      : names(block.split(';', 1)[0], /^  (\w+)(?=\(|,)/gm);
    same(result[name], expected.split(' '), name);
  }
  return result;
}

function snake(s) {
  return s.replace(/([a-z])([A-Z])/g, '$1_$2').toLowerCase();
}

function variants(text, name, count) {
  return sized(names(body(text, 'pub enum ' + name + ' {'), /^    (\w+)(?=[(,])/gm), name, count);
}

function rustFields(source) {
  const result = {};
  for (const [name, count] of Object.entries({
    Subject: 4, Context: 4, Request: 13, Plan: 2, Observed: 19, Comparison: 3,
  })) {
    result[name] = sized(names(body(source, 'pub struct ' + name + "<'a> {"),
      /^    (?:pub )?(\w+):/gm), name, count);
  }
  for (const [name, count] of Object.entries({
    Origin: 3, Backend: 3, Authority: 5, Availability: 3, Operation: 2, Rejection: 21, Coverage: 2,
  })) result[name] = variants(source, name, count);
  result.Value = sized(names(body(source, "pub enum Value<'a> {"), /^    (\w+)(?=[(,])/gm), 'Value', 3);
  same(variants(source, 'Field', 19).map(snake), result.Observed, 'Field / Observed');
  return result;
}

// This fixture was already checked byte-for-byte against the Rust encoder.
// Inspect *all* 17 synthetic outcomes without attempting to validate arbitrary
// external JSON. An identity or a non-null backend is forbidden on every miss.
export function receiptFields(probe, ndjson) {
  const expected = ['supported', ...variants(probe, 'Missing', 4).map(v => 'missing.' + snake(v)),
    ...variants(probe, 'Denied', 12).map(v => 'denied.' + snake(v))];
  check(ndjson.endsWith('\n'), 'fixture newline');
  const rows = ndjson.slice(0, -1).split('\n');
  check(rows.length === expected.length, 'fixture count');
  const fields = new Set();
  const outcomes = [];
  function walk(obj, prefix) {
    for (const [key, value] of Object.entries(obj)) {
      const k = prefix + key;
      fields.add(k);
      if (value !== null && typeof value === 'object') walk(value, k + '.');
    }
  }
  for (const line of rows) {
    let r;
    try { r = JSON.parse(line); } catch { throw new Error('fixture JSON'); }
    check(r !== null && typeof r === 'object' && JSON.stringify(r) === line && Buffer.byteLength(line) <= 640,
      'fixture encoding');
    same(Object.keys(r), ['schema', 'capability', 'status', 'verifiedBackend', 'identity', 'reason'], 'receipt');
    check(r.schema === 'tianxuan.registered_chroot_read.v1' &&
      r.capability === 'read_registered_os_release_id', 'fixture scope');
    if (r.status === 'supported') {
      check(r.reason === null && r.verifiedBackend === 'registered_chroot' && r.identity, 'fixture support');
      same(Object.keys(r.identity), ['registrationLabel', 'distroId', 'osId', 'rootfs', 'release'], 'identity');
      same(Object.keys(r.identity.rootfs), ['device', 'inode'], 'rootfs');
      same(Object.keys(r.identity.release), ['source', 'device', 'inode'], 'release');
    } else {
      check(r.verifiedBackend === null && r.identity === null && typeof r.reason === 'string', 'fixture disclosure');
    }
    outcomes.push(r.reason === null ? r.status : r.status + '.' + r.reason);
    walk(r, '');
  }
  same(outcomes, expected, 'receipt outcomes');
  return { Receipt: sized([...fields], 'receipt paths', 16), Outcome: outcomes };
}

export function runtimeInventory(rust) {
  const fields = rustFields(rust['src/read_only_request.rs']);
  const receipt = receiptFields(rust['src/chroot_probe.rs'], rust['tests/fixtures/chroot-read-v1.ndjson']);
  return { ...receipt, ...fields };
}

export function boundaries(runtime) {
  const result = new Map();
  function add(group, keys, rule) {
    for (const key of keys) {
      const full = group + '.' + key;
      check(!result.has(full), 'duplicate source key');
      result.set(full, rule);
    }
  }
  for (const [group, keys] of Object.entries(UI_FIELDS)) {
    add(group, keys.split(' '),
      ['RuntimeEvidence', 'IdeRuntimeStatus', 'RuntimeCapability'].includes(group) ? '宿主另证' : '展示语义');
  }
  for (const [group, keys] of Object.entries(runtime)) add(group, keys, '不直投');
  add('Direct', [...runtime.Observed, 'shellDenied'], '仅直接基线');
  return result;
}

// The policy column is checked independently of the Chinese explanation. The
// latter is for human review, not machine-verified semantic equivalence.
export function verifyRows(markdown, expected) {
  const seen = new Set();
  for (const line of markdown.split('\n')) {
    if (!line.trimStart().startsWith('|')) continue;
    if (line === '| 字段或取值 | 边界 | 审计结论 |' || line === '| --- | --- | --- |') continue;
    const parsed = /^\| \x60([A-Za-z0-9_.]+)\x60 \| ([^|]+) \| ([^|]+) \|$/u.exec(line);
    check(parsed && parsed[3].trim(), 'malformed audit row');
    const [, key, rule] = parsed;
    check(expected.has(key), 'unrecognized audit key');
    check(!seen.has(key), 'duplicate audit key: ' + key);
    check(rule === expected.get(key), 'wrong projection boundary: ' + key);
    seen.add(key);
  }
  for (const key of expected.keys()) check(seen.has(key), 'missing audit key: ' + key);
  return seen.size;
}

export function audit(rustRoot, flutterRoot, tabletRoot) {
  const rust = loadSnapshot('rust', rustRoot);
  const flutter = loadSnapshot('flutter', flutterRoot);
  loadSnapshot('tablet', tabletRoot);
  const ui = panelFields(flutter['lib/src/runtime_capabilities.dart'], flutter['lib/src/runtime_status.dart']);
  const runtime = runtimeInventory(rust);
  const md = readFileSync(new URL('./RUNTIME_PROJECTION.zh-CN.md', import.meta.url), 'utf8');
  const rows = verifyRows(md, boundaries(runtime));
  return {
    scope: 'historical-source-audit-only',
    pinnedFiles: Object.values(SOURCES).reduce((n, files) => n + Object.keys(files).length, 0),
    panelFields: ui.RuntimeEvidence.length, bindingFields: ui.IdeRuntimeStatus.length,
    capabilities: ui.RuntimeCapability.length, receiptPaths: runtime.Receipt.length,
    syntheticReceipts: runtime.Outcome.length, observations: runtime.Observed.length,
    projectionRows: rows,
    deviceTestPerformed: false, appRuntimeObserved: false,
  };
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  try {
    check(process.argv.length === 5,
      'usage: node ops/verify_runtime_projection.mjs <runtime-core> <tianxuan_flutter_ui> <tablet_app>');
    console.log(JSON.stringify(audit(...process.argv.slice(2)), null, 2));
  } catch (error) {
    console.error(error.code ? 'cannot read audit inputs' : error.message);
    process.exitCode = 1;
  }
}
