// Audit every field of the v0.46.0 legacy settings profile DTO and its Room entity.
// This is a declaration check. The crate's cargo tests cover typed behavior separately.
import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
const [crate, ...extra] = process.argv.slice(2);
if (!crate || extra.length) throw Error('Usage: node check-rust-profile.mjs /path/to/rust/data-contracts');
const baseline = JSON.parse(readFileSync(new URL('baseline.json', import.meta.url), 'utf8'));
const code = readFileSync(join(crate, 'src/lib.rs'), 'utf8');
const snake = name => name.replace(/[A-Z]/g, c => '_' + c.toLowerCase()).replace('ttl1h','ttl_1h');
function fields(name) {
  const body = code.split('pub struct ' + name + ' {')[1].split('\n}')[0];
  const pairs = [...body.matchAll(/^    pub ([a-z0-9_]+): (.+),\r?$/gm)].map(([, k, t]) => [k,t]);
  assert.equal(pairs.length, [...body.matchAll(/^    pub /gm)].length, name);
  return Object.fromEntries(pairs);
}
function flatten(name) {
  const { fields: common, ...rest } = fields(name);
  assert.equal(common, 'SharedFields');
  const shared = fields(common);
  assert.equal(Object.keys(shared).length, 19);
  for (const key of Object.keys(rest)) assert.ok(!Object.hasOwn(shared,key));
  return { ...shared, ...rest };
}
const dtoTypes = {
  String: 'String', 'String?': 'Option<String>', Int: 'i32', 'Int?': 'Option<i32>',
  'Float?': 'Option<f32>', Boolean: 'bool', Long: 'i64',
  'List<AiModelProfileExport>': 'Vec<LegacyProfile>',
};
function dto(expected) {
  return Object.fromEntries(Object.entries(expected).map(([key, f]) => {
    let type = dtoTypes[f.kotlinType];
    if (key === 'apiKey') { assert.equal(f.kotlinType,'String?'); type = 'Option<KeyHandle>'; }
    if (key === 'apiKeys') { assert.equal(f.kotlinType,'List<String>'); type = 'Vec<KeyHandle>'; }
    assert.ok(type, key);
    return [snake(key), type];
  }));
}
const stored = flatten('StoredModel');
const transfer = flatten('LegacyProfile');
const bundle = fields('LegacyBundle');
assert.deepEqual(transfer, dto(baseline.modelProfile.profileFields));
assert.deepEqual(bundle, dto(baseline.modelProfile.bundleFields));
const expected = Object.fromEntries(Object.entries(baseline.room.tables.harness_models.columns).map(([key, col]) => {
  const nullable = !col.notNull;
  const rust = { TEXT: 'String', INTEGER: 'i32', REAL: 'f32' }[col.affinity];
  assert.ok(rust, key);
  const ty = key === 'createdAt' ? 'i64' :
    key === 'isActive' || baseline.modelProfile.profileFields[key]?.kotlinType === 'Boolean' ? 'bool' : rust;
  assert.equal({ String: 'TEXT', i32: 'INTEGER', i64: 'INTEGER', bool: 'INTEGER', f32: 'REAL' }[ty], col.affinity);
  return [snake(key), nullable ? 'Option<' + ty + '>' : ty];
}));
assert.deepEqual(stored, expected);
const difference = (a,b) => Object.keys(a).filter(k => !Object.hasOwn(b,k)).sort();
assert.deepEqual(difference(stored, transfer), baseline.modelProfile.omitted.map(snake).sort());
assert.deepEqual(difference(transfer, stored), baseline.modelProfile.transportOnly.map(snake).sort());
console.log(JSON.stringify({ commit: baseline.commit, entity: Object.keys(stored).length, profile: Object.keys(transfer).length,
  bundle: Object.keys(bundle).length, privateOrLocalOnly: difference(stored, transfer), transportOnly: difference(transfer, stored),
  scope: 'typed declarations, not a JSON parser or full backup', status: 'ok' }));
