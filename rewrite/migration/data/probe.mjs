// Replays ONLY reviewed, hash-locked public SQL, never app or device databases.
// Usage: node probe.mjs path/to/pristine-source [--write]
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { lstatSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { sep, resolve } from 'node:path';
import { DatabaseSync } from 'node:sqlite';

const [root, mode, ...extra] = process.argv.slice(2);
if (!root || (mode && mode !== '--write') || extra.length)
  throw Error('Usage: node probe.mjs path/to/v0.46.0 [--write]');
const base = realpathSync(root);
const file = name => new URL(name, import.meta.url);
const json = value => JSON.stringify(value, null, 2) + '\n';
const digest = data => createHash('sha256').update(data).digest('hex');
const lockBytes = readFileSync(file('source-lock.json'));
const lock = JSON.parse(lockBytes);
const rev = '4fd6a503b33ec1888824957bfdbbd71735716024';
assert.equal(lock.commit, rev);
assert.equal(lock.tag, 'v0.46.0');
assert.equal(lock.repository, 'https://github.com/xiaozhe7772222/tianxuan');
assert.equal(Object.keys(lock.files).length, 85);
assert.equal(digest(JSON.stringify(lock.files)), 'd3a3e523452713c254ff5f0c746538c72e7768a9ffe6a72df61470ae42361c6e');
const src = new Map();
for (const [name, expected] of Object.entries(lock.files)) {
  const path = resolve(base, name);
  assert.ok(realpathSync(path).startsWith(base + sep) && lstatSync(path).isFile(), name);
  const bytes = readFileSync(path);
  if (digest(bytes) !== expected) throw Error('Not the pinned release bytes: ' + name);
  src.set(name, bytes.toString('utf8'));
}
function pathOf(name) {
  const hits = [...src.keys()].filter(p => p.endsWith('/' + name));
  assert.equal(hits.length, 1, name);
  return hits[0];
}
const read = name => src.get(pathOf(name));
const versions = Array.from({ length: 42 }, (_, i) => i + 16);
const schemas = new Map(versions.map(v => {
  const schema = JSON.parse(read(v + '.json')).database;
  assert.equal(schema.version, v);
  return [v, schema];
}));
const schema = schemas.get(57);
const registry = read('MigrationRegistry.kt');
const registered = [...registry.matchAll(/^\s*MIGRATION_(\d+)_(\d+),/gm)]
  .map(([, from, to]) => [+from, +to]);
assert.deepEqual(registered, Array.from({ length: 30 }, (_, i) => [i + 27, i + 28]));
assert.match(registry, /MIGRATION_CHAIN_START_VERSION: Int = 27/);
assert.match(read('AppDatabase.kt'), /SCHEMA_VERSION: Int = 57/);
assert.match(read('AppModule.kt'), /"tianxuan\.db"[\s\S]*\.addMigrations\(\*ALL_MIGRATIONS/);
assert.match(read('AndroidManifest.xml'), /android:allowBackup="false"/);
assert.match(read('SettingsDataStore.kt'), /preferencesDataStore\(name = "settings"\)/);
const moves = new Map();
const lineAt = (txt, i) => txt.slice(0, i).split('\n').length;
for (const [name, txt] of src) {
  if (!/\/[^/]*Migrations[^/]*\.kt$/.test(name)) continue;
  for (const hit of txt.matchAll(/^val MIGRATION_(\d+)_(\d+) = object : Migration\((\d+), (\d+)\) \{([\s\S]*?)^\}/gm)) {
    const [, a, b, c, d, body] = hit;
    assert.equal(a, c); assert.equal(b, d);
    const sql = [...body.matchAll(/db\.execSQL\(\s*(?:"""([\s\S]*?)"""|"([^"]*)")/g)]
      .map(([, multi, single]) => (multi ?? single).trim());
    assert.equal(sql.length, [...body.matchAll(/db\.execSQL\(/g)].length);
    assert.ok(sql.every(s => /^(?:CREATE|INSERT|ALTER|UPDATE|DROP) /.test(s)));
    assert.ok(!moves.has(+a));
    moves.set(+a, { from: +a, to: +b, source: name, line: lineAt(txt, hit.index), sql });
  }
}
assert.equal(moves.size, registered.length);
const migrations = registered.map(([from, to]) => {
  const { sql, ...m } = moves.get(from);
  assert.equal(m.to, to);
  return { ...m, statements: sql.length, sqlSha256: digest(JSON.stringify(sql)) };
});
assert.equal(migrations.reduce((a, m) => a + m.statements, 0), 121);

// The export DTO is deliberately distinct from the persistent entity.
function fieldsFor(name) {
  const txt = read('AiModelExport.kt').split('data class ' + name + '(')[1].split('\n)')[0];
  return Object.fromEntries([...txt.matchAll(/^\s*val (\w+): ([^ ]+) = (.+),$/gm)]
    .map(([, field, kotlinType, defaultExpression]) => [field, { kotlinType, defaultExpression }]));
}
const profileFields = fieldsFor('AiModelProfileExport');
const bundleFields = fieldsFor('AiModelProfileBundle');
const columns = e => Object.fromEntries(e.fields.map(f => [f.columnName, {
  affinity: f.affinity, notNull: !!f.notNull, sqlDefault: f.defaultValue ?? null, fieldPath: f.fieldPath,
}]));
const tables = Object.fromEntries(schema.entities.map(e => [e.tableName, {
  columns: columns(e), primaryKey: e.primaryKey,
  indexes: (e.indices || []).map(({ createSql, ...meta }) => meta),
  foreignKeys: e.foreignKeys || [],
}]));
const omitted = Object.keys(tables.harness_models.columns).filter(c => !Object.hasOwn(profileFields, c));
assert.deepEqual(omitted, ['secretRef', 'isActive', 'createdAt', 'apiKeyCount', 'compactionKeepRecentTokens', 'compactionReserveTokens']);
const transportOnly = Object.keys(profileFields).filter(c => !Object.hasOwn(tables.harness_models.columns, c));
assert.deepEqual(transportOnly, ['apiKey', 'apiKeys']);
const prefs = {};
for (const [name, txt] of src) {
  if (!name.startsWith('core/datastore/src/main/')) continue;
  const matches = [...txt.matchAll(/\b(\w+)PreferencesKey\("([^"]+)"\)/g)];
  assert.equal(matches.length, [...txt.matchAll(/\b\w+PreferencesKey\(/g)].length);
  for (const match of matches) {
    const [, type, key] = match;
    const ent = prefs[key] ??= { type, dynamic: key.includes('$'), locations: [] };
    assert.equal(ent.type, type);
    ent.locations.push({ source: name, line: lineAt(txt, match.index) });
  }
}
const dynamic = Object.values(prefs).filter(p => p.dynamic).length;
const literal = Object.keys(prefs).length - dynamic;
assert.deepEqual([literal, dynamic], [89, 13]);
const baseline = {
  format: 'tianxuan-contract/v1', repository: lock.repository, tag: lock.tag, commit: rev,
  room: { database: 'tianxuan.db', version: schema.version, identityHash: schema.identityHash,
    snapshotHashes: Object.fromEntries(versions.map(v => [v, schemas.get(v).identityHash])),
    firstRegisteredVersion: 27, migrations, tables },
  dataStore: { name: 'settings', literal, dynamic, keys: prefs },
  modelProfile: { schemaVersion: 1, inputs: ['bundle', 'single', 'array'],
    profileFields, bundleFields, omitted, transportOnly, includeApiKeysDefault: false,
    stillPresentWhenKeysExcluded: ['customHeaders', 'baseUrl'] },
  auxiliary: {
    allowBackup: false,
    blob: { prefix: '@@TIANXUAN_BLOB@@:', inlineBelowUtf16Units: 49152, encoding: 'UTF-8', directory: 'harness_blobs' },
    embedding: { magic: '0x7fc05458', version: 1, headerBytes: 44, words: 'little-endian',
      payload: 'f32le', checksum: 'SHA-256', hashStringLength: 'u32be UTF-8 byte count' },
    workspace: { container: 'ZIP', comment: 'TianXuan workspace ZIP v1', fullBackup: false },
  },
};
assert.match(read('HarnessBlobStore.kt'), /payloadJson\.length < MAX_INLINE_PAYLOAD_CHARS/);
assert.match(read('HarnessBlobStore.kt'), /MAX_INLINE_PAYLOAD_CHARS = 48 \* 1024/);
assert.match(read('EmbeddingCache.kt'), /MAGIC = 0x7fc05458/);
assert.match(read('ModelProfilesScreen.kt'), /var includeKeys by remember \{ mutableStateOf\(false\) \}/);

const ident = name => {
  assert.match(name, /^[A-Za-z_][A-Za-z_0-9]*$/);
  return '"' + name + '"';
};
function open(v) {
  const db = new DatabaseSync(':memory:', { enableForeignKeyConstraints: true });
  for (const e of schemas.get(v).entities) {
    for (const entry of [e, ...e.indices || []]) {
      const ddl = entry.createSql.replaceAll('$' + '{TABLE_NAME}', e.tableName);
      assert.match(ddl, /^CREATE (?:UNIQUE )?(?:TABLE|INDEX) /);
      db.exec(ddl);
    }
  }
  return db;
}
function migrate(db, version) {
  db.exec('BEGIN');
  try {
    for (let n = version; n < 57; n++) {
      for (const sql of moves.get(n).sql) {
        // Model v52's hasColumn checks and v45's protected duplicate-column additions.
        if (n === 52) {
          const table = sql.split(' ')[2];
          if (db.prepare('PRAGMA table_info(' + table + ')').all().some(f => f.name === 'runMode')) continue;
        }
        try { db.exec(sql); }
        catch (err) {
          if (n === 45 && /duplicate column name: defaultModel(Id|Variant)/.test(err.message)) continue;
          throw err;
        }
      }
    }
    db.exec('COMMIT');
  } catch (err) { db.exec('ROLLBACK'); throw err; }
}
function inspect(db) {
  const result = {};
  for (const { name } of db.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name").all()) {
    const tab = ident(name);
    const pragma = sql => db.prepare('PRAGMA ' + sql + '(' + tab + ')').all();
    const cols = pragma('table_info');
    const indices = pragma('index_list').filter(i => i.origin !== 'pk').map(i => [
      i.name, { unique: i.unique, partial: i.partial, ordering:
        db.prepare('PRAGMA index_xinfo(' + ident(i.name) + ')').all()
          .filter(r => r.key).map(r => [r.name, r.desc, r.coll]) }]);
    result[name] = {
      columns: Object.fromEntries(cols.map(c => [c.name, [c.type, c.notnull, c.pk]])),
      defaults: Object.fromEntries(cols.filter(c => c.dflt_value !== null).map(c => [c.name, c.dflt_value])),
      indexes: Object.fromEntries(indices),
      fks: pragma('foreign_key_list').map(f => [f.table, f.from, f.to, f.on_update, f.on_delete, f.match]),
    };
  }
  return result;
}
const fresh = open(57);
const expected = inspect(fresh);
const sqlite = fresh.prepare('SELECT sqlite_version() AS v').get().v;
fresh.close();
const totals = {
  tables: Object.keys(expected).length,
  columns: Object.values(expected).reduce((s, e) => s + Object.keys(e.columns).length, 0),
  declaredDefaults: Object.values(expected).reduce((s, e) => s + Object.keys(e.defaults).length, 0),
  declaredIndexes: Object.values(expected).reduce((s, e) => s + Object.keys(e.indexes).length, 0),
  foreignKeys: Object.values(expected).reduce((s, e) => s + e.fks.length, 0),
};
assert.deepEqual(totals, { tables: 39, columns: 371, declaredDefaults: 25, declaredIndexes: 33, foreignKeys: 3 });

// One row spanning every source column, with a second independent run for SQL NULLs.
// Sentinels are storage-level values, not valid user objects, credentials, or scheduled work.
function seed(db, version, nullables) {
  const records = {};
  for (const e of schemas.get(version).entities) {
    const t = e.tableName;
    const row = {};
    for (const [i, f] of e.fields.entries()) {
      const c = f.columnName;
      const fk = e.foreignKeys?.find(k => k.columns.includes(c));
      if (nullables && !f.notNull) row[c] = null;
      else if (fk) row[c] = records[fk.table][fk.referencedColumns[0]];
      else if (f.affinity === 'INTEGER') row[c] = BigInt(1001 + i);
      else if (f.affinity === 'REAL') row[c] = 0.25 + i;
      else if (f.affinity === 'BLOB') row[c] = Uint8Array.from([0, 255, 42, i]);
      else { assert.equal(f.affinity, 'TEXT'); row[c] = '  夹具🌌\r\n' + t + '.' + c; }
    }
    const names = Object.keys(row);
    db.prepare('INSERT INTO ' + ident(t) + ' (' + names.map(ident) + ') VALUES (' + names.map(() => '?') + ')')
      .run(...Object.values(row));
    records[t] = row;
  }
  return records;
}
function checkRows(db, records) {
  let count = 0;
  for (const [source, row] of Object.entries(records)) {
    const legacy = source === 'harness_messages';
    const table = legacy ? 'harness_entries' : source;
    const names = Object.keys(row).map(k => legacy && k === 'type' ? 'entryType' : k);
    const stmt = db.prepare('SELECT ' + names.map(ident) + ' FROM ' + ident(table));
    stmt.setReadBigInts(true);
    const matches = stmt.all();
    assert.equal(matches.length, 1, table);
    for (const name of names) {
      const val = legacy && name === 'entryType' ? 'message' : row[name];
      assert.deepEqual(matches[0][name], val, table + '.' + name);
      count++;
    }
  }
  return count;
}
const trials = [];
for (let v = 27; v <= 57; v++) {
  for (const nullables of [false, true]) {
    const db = open(v);
    const records = seed(db, v, nullables);
    migrate(db, v);
    const actual = inspect(db);
    assert.deepEqual(Object.keys(actual), Object.keys(expected));
    const additionalDefaults = {};
    const orderDiff = {};
    for (const [table, want] of Object.entries(expected)) {
      const got = actual[table];
      for (const section of ['columns', 'indexes', 'fks']) assert.deepEqual(got[section], want[section], v + ' ' + table + ' ' + section);
      for (const [c, d] of Object.entries(want.defaults)) assert.equal(got.defaults[c], d);
      for (const [c, d] of Object.entries(got.defaults)) {
        if (!Object.hasOwn(want.defaults, c)) additionalDefaults[table + '.' + c] = d;
      }
      if (Object.keys(got.columns).join() !== Object.keys(want.columns).join()) orderDiff[table] = Object.keys(got.columns);
    }
    const checked = checkRows(db, records);
    assert.deepEqual(db.prepare('PRAGMA foreign_key_check').all(), []);
    assert.equal(db.prepare('PRAGMA integrity_check').get().integrity_check, 'ok');
    if (!nullables) trials.push({ from: v, to: 57, tablesSeeded: Object.keys(records).length, fieldsCheckedPerPass: checked,
      additionalDefaults, orderDiff, foreignKeyCheck: 'ok', integrityCheck: 'ok' });
    else assert.equal(trials.at(-1).fieldsCheckedPerPass, checked);
    db.close();
  }
}
const fixture = open(29);
for (const [id, session, time] of [['a','s',14],['b','s',10],['c','s',10],['d','s2',11]]) {
  fixture.prepare("INSERT INTO harness_messages(id,sessionId,createdAt,type,payloadJson) VALUES(?,?,?,'user',?)")
    .run(id, session, time, JSON.stringify({ text: '天玄🌈\r\n' + id }));
}
migrate(fixture, 29);
const links = fixture.prepare('SELECT id, parentId, payloadJson FROM harness_entries ORDER BY id').all();
assert.deepEqual(links.map(r => [r.id, r.parentId]), [['a','c'],['b',null],['c','b'],['d',null]]);
assert.ok(links.every(r => JSON.parse(r.payloadJson).text === '天玄🌈\r\n' + r.id));
assert.equal(fixture.prepare('SELECT count(*) AS n FROM harness_lanes').get().n, 0);
fixture.close();
function sparseInsert(v) {
  const db = open(v);
  migrate(db, v);
  try {
    db.exec("INSERT INTO kb_documents (id,name,createdAt,updatedAt) VALUES ('fixture','fixture',1,2)");
    return 'inserted';
  } catch (err) {
    if (!err.message.includes('NOT NULL constraint failed: kb_documents.source')) throw err;
    return 'missing required source';
  } finally { db.close(); }
}
const sparse = { from53: sparseInsert(53), fresh57: sparseInsert(57) };
assert.deepEqual(sparse, { from53: 'inserted', fresh57: 'missing required source' });
const replay = {
  commit: rev, scope: 'Host in-memory SQLite; NOT Room, Android, Keystore, JNI or Rust execution.',
  totals, passesPerStart: ['all source fields populated', 'nullable columns SQL NULL'],
  syntheticFieldsChecked: trials.reduce((n, t) => n + t.fieldsCheckedPerPass * 2, 0),
  starts: trials, v29ParentTieBreakAndLazyLanes: 'ok', sparseKnowledgeInsert: sparse,
};
for (const [name, data] of [['baseline.json', baseline], ['replay-results.json', replay]]) {
  if (mode === '--write') writeFileSync(file(name), json(data));
  else assert.equal(readFileSync(file(name), 'utf8').replaceAll('\r\n', '\n'), json(data), 'Mismatch: ' + name);
}
console.log(JSON.stringify({ revision: rev, sqlite, ...totals, literal, dynamic,
  sqlStatements: 121, startingPaths: 30, freshControls: 1,
  syntheticFieldsChecked: replay.syntheticFieldsChecked, sparse, status: 'ok' }));

// Shared exclusively with the offline branch fixtures in acceptance.mjs.
export { open, migrate };
