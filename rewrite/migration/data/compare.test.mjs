import test from 'node:test';
import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { compare } from './compare.mjs';

const baseline = JSON.parse(readFileSync(new URL('baseline.json', import.meta.url), 'utf8'));

test('control: declarative parity ignores only source locations and object order', () => {
  const c = structuredClone(baseline);
  c.room.tables = Object.fromEntries(Object.entries(c.room.tables).reverse());
  for (const key of Object.values(c.dataStore.keys)) delete key.locations;
  for (const m of c.room.migrations) { delete m.line; delete m.source; }
  assert.deepEqual(compare(c).differences, []);
});

test('every missing table, column, preference, transport field or migration is visible', () => {
  const c = structuredClone(baseline);
  let count = 0;
  function omit(parent, name, path) {
    const old = parent[name];
    delete parent[name];
    const result = compare(c);
    assert.equal(result.match, false, path);
    assert.deepEqual(result.differences, [{ path, issue: 'missing' }]);
    parent[name] = old;
    count++;
  }
  for (const [table, info] of Object.entries(c.room.tables)) {
    const prefix = '/room/tables/' + table;
    omit(c.room.tables, table, prefix);
    for (const name of Object.keys(info.columns)) omit(info.columns, name, prefix + '/columns/' + name);
    omit(info, 'primaryKey', prefix + '/primaryKey');
    for (const key of ['indexes', 'foreignKeys']) {
      for (const index of info[key].keys()) omit(info[key], index, prefix + '/' + key + '/' + index);
    }
  }
  for (const name of Object.keys(c.dataStore.keys)) omit(c.dataStore.keys, name, '/dataStore/keys/' + name);
  for (const segment of ['profileFields', 'bundleFields']) {
    for (const name of Object.keys(c.modelProfile[segment])) omit(c.modelProfile[segment], name, '/modelProfile/' + segment + '/' + name);
  }
  for (const i of c.room.migrations.keys()) omit(c.room.migrations, i, '/room/migrations/' + i);
  assert.equal(count, 39 + 371 + 39 + 33 + 3 + 102 + 22 + 4 + 30);
  assert.equal(compare(c).match, true);
});

test('wrong types, defaults, order, sensitive policy and unknown keys are reported without values', () => {
  const c = structuredClone(baseline);
  c.room.tables.harness_sessions.columns.origin.sqlDefault = null;
  c.room.tables.kb_chunks.columns.embedding.affinity = 'TEXT';
  c.room.tables.harness_lanes.primaryKey.columnNames.reverse();
  c.room.tables.workflows.columns.id.notNull = 'true';
  c.room.tables.workflow_schedules.foreignKeys[0].onDelete = 'NO ACTION';
  c.room.migrations[0].sqlSha256 = 'other';
  c.dataStore.keys.selected_distribution.dynamic = true;
  c.dataStore.keys.terminal_font_size.type = 'float';
  c.modelProfile.includeApiKeysDefault = true;
  c.auxiliary.blob.inlineBelowUtf16Units = 49151;
  c.auxiliary.embedding.hashStringLength = 'u32le';
  c.modelProfile.profileFields.syntheticNameNotForOutput = 'syntheticValueNotForOutput';
  c.room.identityHash = 'syntheticValueNotForOutput';
  const result = compare(c);
  assert.equal(result.match, false);
  assert.equal(result.differences.length, 14);
  assert.equal(result.differences.filter(entry => entry.issue === 'wrong_type').length, 2);
  assert.doesNotMatch(JSON.stringify(result), /synthetic(Name|Value)NotForOutput/);
});

test('missing sections, malformed shape and unexpected own keys cannot count as equal', () => {
  for (const c of [false, null, 7, [], '', {}, { dataStore: 123 }, { ...baseline, room: null }]) {
    assert.equal(compare(c).match, false);
  }
  const c = structuredClone(baseline);
  Object.defineProperty(c.dataStore.keys, '__proto__', { value: {}, enumerable: true });
  assert.equal(compare(c).match, false);
});

test('CLI distinguishes control, contract drift and invalid input without echoing input', () => {
  const run = input => spawnSync(process.execPath, ['compare.mjs', input], {
    cwd: new URL('.', import.meta.url), encoding: 'utf8',
  });
  const ok = run('baseline.json');
  assert.equal(ok.status, 0);
  assert.equal(JSON.parse(ok.stdout).match, true);
  const drift = run('source-lock.json');
  assert.equal(drift.status, 1);
  assert.equal(JSON.parse(drift.stdout).match, false);
  const bad = run('compare.mjs');
  assert.equal(bad.status, 2);
  assert.equal(bad.stdout, '');
});
