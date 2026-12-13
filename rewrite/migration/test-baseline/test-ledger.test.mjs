import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { kotlinCases, validateTree } from './test-ledger.mjs';

const file = name => readFileSync(new URL(name, import.meta.url), 'utf8');
const index = JSON.parse(file('./test-sources.json'));
const rows = file('./test-cases.jsonl').trimEnd().split('\n').map(line => JSON.parse(line));
const header = 'package tests.test\nimport org.junit.Test\n';

test('SDK annotations expand explicitly, method overrides class, backticks and UTF-8 BOM survive', () => {
  const text = '\uFEFF' + header + '@Config(sdk = [29, 35])\nclass First {\n' +
    '  @Test fun `a b`() {}\n' +
    '  @Test @Config(sdk = [35]) fun c() {}\n}\n' +
    'class Second {\n  @Test(timeout = 5_000)\n  fun d() {}\n}\n';
  assert.deepEqual(kotlinCases(text, 'Fixture.kt'), [
    { name: 'tests.test.First#a b', line: 5, sdk: 29 },
    { name: 'tests.test.First#a b', line: 5, sdk: 35 },
    { name: 'tests.test.First#c', line: 6, sdk: 35 },
    { name: 'tests.test.Second#d', line: 9, sdk: null, testOptions: 'timeout = 5_000' },
  ]);
});

test('unrecognized shapes fail closed rather than silently dropping a method or SDK', () => {
  for (const example of ['@Test fun unsupported(x: Int) {}', '@Test @Unknown fun x() {}',
    '@Test @Config(sdk = [UNKNOWN]) fun x() {}', '@Ignore\n@Test fun x() {}']) {
    assert.throws(() => kotlinCases(header + 'class Unsupported {\n' + example + '\n}', 'Fixture.kt'));
  }
  assert.deepEqual(kotlinCases(header + 'class Helper {}', 'NoTests.kt'), []);
});

test('mismatched commits, absent files and duplicate hashes cannot weaken the baseline gate', () => {
  assert.throws(() => validateTree({}), /unexpected baseline/);
  const minimal = { baselineCommit: index.baselineCommit, gitTree: index.gitTree, files: [] };
  assert.throws(() => validateTree(minimal), /unexpected path count/);
  const bad = { path: 'should-not-match', oid: 'f'.repeat(40) };
  assert.throws(() => validateTree({ ...minimal, fileCount: 1860, files: Array(1860).fill(bad) }),
    /ordered source path/);
});

test('pinned test suite scope is explicit and remains unexecuted', () => {
  assert.equal(index.baselineCommit, '4fd6a503b33ec1888824957bfdbbd71735716024');
  assert.equal(index.moduleCount, 32);
  assert.equal(index.unitModuleCount, 22);
  assert.deepEqual(index.suites, {
    unit: { files: 313, declarations: 2004, rows: 2041 },
    device: { files: 1, declarations: 1, rows: 1 },
    profile: { files: 1, declarations: 1, rows: 1 },
    ops: { files: 6, declarations: 43, rows: 43 },
    web: { files: 2, declarations: 4, rows: 4 },
  });
  assert.deepEqual(index.sdkAlternatives, { 29: 37, 34: 267, 35: 98, unspecified: 1639 });
  assert.equal(index.execution, 'not-run');
  assert.equal(rows.length, 2090);
  assert.ok(rows.every(r => r.execution === 'not-run' && r.migration === 'unmapped'));
});

test('all sourced identities, module totals and line references are internally consistent', () => {
  assert.equal(index.sources.length, 323);
  assert.equal(index.modules.length, 32);
  const files = new Map(index.sources.map(f => [f.path, f]));
  const modules = new Set(index.modules.map(m => m.id));
  const keys = new Set();
  assert.equal(files.size, index.sources.length);
  assert.equal(modules.size, index.moduleCount);
  for (const row of rows) {
    const source = files.get(row.path);
    assert.ok(source);
    assert.equal(source.module, row.module);
    assert.equal(source.suite, row.suite);
    assert.ok(row.module === null || modules.has(row.module));
    assert.ok(Number.isInteger(row.line) && row.line > 0);
    const key = [row.suite, row.module ?? row.path, row.name, row.sdk].join('\0');
    assert.ok(!keys.has(key));
    keys.add(key);
  }
  for (const f of files.values()) {
    assert.match(f.oid, /^[a-f0-9]{40}$/);
    const owned = rows.filter(r => r.path === f.path);
    assert.equal(owned.length, f.rows);
    assert.equal(new Set(owned.map(r => r.line)).size, f.declarations);
  }
  for (const mod of index.modules) {
    for (const suite of ['unit','device','profile']) {
      const owned = rows.filter(r => r.module === mod.id && r.suite === suite);
      assert.equal(mod[suite].rows, owned.length);
      assert.equal(mod[suite].declarations, new Set(owned.map(r => r.path + ':' + r.line)).size);
      assert.equal(mod[suite].files, index.sources.filter(s => s.module === mod.id && s.suite === suite).length);
    }
  }
  assert.equal(index.sources.filter(f => !f.rows).length, 1);
  assert.equal(index.sources.find(f => !f.rows).path, 'app/src/test/java/top/wkbin/tianxuan/runtime/FakeLinuxRuntime.kt');
});

test('release-specific and device-only contracts are not conflated with unit execution', () => {
  assert.equal(rows.filter(r => r.path.endsWith('/CrashReportPrivacyTest.kt')).length, 22);
  assert.equal(rows.filter(r => r.path.endsWith('/ModelDiscoveryBoundaryTest.kt')).length, 10);
  assert.equal(rows.filter(r => r.module === 'tools').length, 52);
  assert.equal(rows.find(r => r.suite === 'device').name.split('#')[1],
    'twoSyntheticPagesCrossTheRealIsolatedBinderWithoutPublishing');
  assert.equal(rows.find(r => r.suite === 'profile').name.split('#')[1], 'generateStartupProfile');
  const multi = new Map();
  for (const row of rows.filter(r => r.suite === 'unit')) {
    const key = row.path + ':' + row.line;
    if (!multi.has(key)) multi.set(key, []);
    multi.get(key).push(row.sdk);
  }
  const expanded = [...multi.values()].filter(c => c.length > 1);
  assert.equal(expanded.length, 37);
  for (const alternatives of expanded) assert.deepEqual(alternatives, [29, 35]);
});
