import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { declaration, fingerprint, hits, verify } from './verify_oneplus_runtime.mjs';

test('interface defaults do not create extra members', () => {
  const sample = 'interface Contract {\n    val state: String\n    suspend fun work(\n        id: Int,\n    ) = error("unavailable")\n}\nclass Next {\n    fun unrelated() = 1\n}';
  assert.deepEqual(declaration(sample, 'Contract', 'api'), [{ line: 2, key: 'state' }, { line: 3, key: 'work' }]);
});

test('constructor field order, annotations and callbacks; no derived properties', () => {
  const sample = 'data class Pair(\n    @PrimaryKey val id: String,\n    val cb: ((Int) -> Unit)? = null,\n) {\n    val derived: Boolean = true\n}';
  assert.deepEqual(declaration(sample, 'Pair', 'fields'), [{ line: 2, key: 'id' }, { line: 3, key: 'cb' }]);
  assert.equal(declaration('data class Note(val id: Int, val message: String)', 'Note', 'fields').length, 2);
});

test('missing contracts and unfinished definitions fail', () => {
  assert.throws(() => declaration('class X', 'Y', 'fields'), /missing/);
  assert.throws(() => declaration('interface X {\n    fun x()', 'X', 'api'), /unterminated/);
});

test('index includes path-only binary, comments and indirect workflow references', () => {
  assert.deepEqual(hits('libproot.so', undefined), { terms: ['path'], calls: [] });
  assert.deepEqual(hits('build.kt', '// PRoot\nval x = ShellCommand("example")\n// .l2s\n// chroot'), {
    terms: [1, 3, 4], calls: [2],
  });
});

test('fingerprint binds every path and blob, independent of traversal order', () => {
  const a = ['a', { blob: '1' }], b = ['b', { blob: '2' }];
  const first = fingerprint([a, b]);
  assert.equal(first, fingerprint([b, a]));
  assert.notEqual(first, fingerprint([a, ['b', { blob: '3' }]]));
  assert.notEqual(first, fingerprint([a, ['c', b[1]]]));
  assert.throws(() => verify(new Map([a, b])), /not the exact/);
});

test('checked-in evidence covers each public runtime entry and all tracked constructor fields', () => {
  const tsv = readFileSync(new URL('./oneplus-runtime-v0.46.0.tsv', import.meta.url), 'utf8');
  const rows = tsv.trimEnd().split('\n').slice(1).map(row => row.split('\t'));
  assert.equal(new Set(rows.map(row => row[0])).size, rows.length);
  assert.ok(rows.every(row => row.length === 5 && /^[0-9a-f]{40}$/.test(row[1])));
  const contracts = rows.flatMap(row => row[4] === '-' ? [] : row[4].split(';'));
  assert.equal(contracts.length, 31);
  const runtime = contracts.find(value => value.startsWith('LinuxRuntime:'));
  assert.equal(runtime.split(',').length, 29);
  const apiNames = new Set(['LinuxRuntime', 'LinuxSession', 'ShellExecutor', 'PtyManager', 'ProcessRegistry', 'TerminalProcess']);
  const counts = [0, 0];
  for (const contract of contracts) {
    const [name, entries] = contract.split(':');
    counts[apiNames.has(name) ? 0 : 1] += entries.split(',').length;
  }
  assert.deepEqual(counts, [52, 119]);
});
