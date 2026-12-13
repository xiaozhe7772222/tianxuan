// Node 24; only synthetic rows in an in-memory DB. No app DB, credentials, or network.
// Replays actual DDL, not Room's Android runtime or the entire 53 -> 57 migration chain.
// Run: node evidence/sqlite.mjs /path/to/tianxuan-v0.46.0
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';

if (process.argv.length !== 3) throw Error('Usage: node sqlite.mjs /path/to/tianxuan-v0.46.0');
await import('./verify.mjs'); // Checks 14 public blobs and the complete synthetic TSV; no --write.
const root = process.argv[2];
const local = file => readFileSync(new URL(file, import.meta.url), 'utf8');
const contract = JSON.parse(local('format.json'));

function lockedSource(filename, sha) {
  const paths = Object.keys(contract.source.gitBlobs).filter(p => p.endsWith('/' + filename));
  assert.equal(paths.length, 1);
  const raw = readFileSync(join(root, paths[0]));
  // Hash exactly the buffer we are about to use for DDL.
  assert.equal(createHash('sha1').update('blob ' + raw.length + '\0').update(raw).digest('hex'), sha);
  return raw.toString('utf8');
}

const schema = JSON.parse(lockedSource('57.json', '843630a285625d9e5725470279211763111024dc')).database;
const sql53 = lockedSource('KnowledgeMigrations.kt', '21562321df974c18fca0705da4a9069dd35bb354');
const migrated = Array.from(
  sql53.matchAll(/db\.execSQL\(\s*(?:"""([\s\S]+?)"""\.trimIndent\(\)|"([^"]+)")\s*,?\s*\)/g),
  m => (m[1] ?? m[2]).trim(),
);
const fresh = ['kb_documents', 'kb_chunks'].flatMap(table => {
  const entity = schema.entities.find(e => e.tableName === table);
  return [entity.createSql, ...(entity.indices ?? []).map(i => i.createSql)]
    .map(sql => sql.replaceAll('$' + '{TABLE_NAME}', table));
});
for (const statements of [migrated, fresh]) {
  assert.equal(statements.length, 3);
  assert.match(statements[0], /^CREATE TABLE IF NOT EXISTS .kb_documents./);
  assert.match(statements[1], /^CREATE TABLE IF NOT EXISTS .kb_chunks./);
  assert.match(statements[2], /^CREATE INDEX IF NOT EXISTS .index_kb_chunks_docId./);
}

const fixtures = local('fixtures.tsv').trimEnd().split(/\r?\n/).slice(1).map(line => {
  const f = line.split('\t');
  const text = i => Buffer.from(f[i], 'hex').toString('utf8');
  return {
    id: text(7), docId: text(6), chunkIndex: Number(f[8]), text: text(9), tokenCount: 17,
    body: Buffer.from(f[10], 'hex'), blob: Buffer.from(f[11], 'hex'), valid: f[1] === 'hit',
  };
});
assert.equal(fixtures.length, 20);
const summary = [];
for (const [path, statements, tokenDefault] of [['53-54', migrated, '0'], ['57', fresh, null]]) {
  const db = new DatabaseSync(':memory:', { enableForeignKeyConstraints: true });
  try {
    for (const sql of statements) db.exec(sql);
    assert.equal(db.prepare('PRAGMA foreign_keys').get().foreign_keys, 1);
    const columns = db.prepare('PRAGMA table_info(kb_chunks)').all();
    assert.deepEqual(columns.map(c => [c.name, c.type, !c.notnull]),
      contract.roomColumns.map(c => [c.name, c.affinity, c.nullable]));
    assert.equal(columns.find(c => c.name === 'tokenCount').dflt_value, tokenDefault);

    const putDoc = db.prepare('INSERT OR REPLACE INTO kb_documents ' +
      '(id,name,source,contentHash,status,chunkCount,errorMessage,createdAt,updatedAt) VALUES (?,?,?,?,?,?,?,?,?)');
    const getDoc = db.prepare('SELECT * FROM kb_documents WHERE id = ?');
    getDoc.setReadBigInts(true); // Preserve signed 64-bit timestamps, including values outside JS safe integers.
    const putChunk = db.prepare('INSERT OR REPLACE INTO kb_chunks ' +
      '(id,docId,chunkIndex,text,embedding,tokenCount) VALUES (?,?,?,?,?,?)');
    const getChunks = db.prepare('SELECT * FROM kb_chunks WHERE docId = ? ORDER BY chunkIndex ASC, id ASC');
    const omitTokens = db.prepare('INSERT INTO kb_chunks (id,docId,chunkIndex,text) VALUES (?,?,?,?)');
    const read = docId => getChunks.all(docId).map(row => ({
      ...row, embedding: row.embedding === null ? null : Buffer.from(row.embedding),
    }));
    const count = { path, tokenDefault, reads: 0, replacements: 0, rollbacks: 0, parentReplaceCascades: 0, commits: 0 };

    for (const f of fixtures) {
      db.exec('BEGIN');
      const parent = [f.docId, 'synthetic', 'text', 'fixture', 'local', 2, null,
        9007199254740993n, 9223372036854775807n];
      putDoc.run(...parent);
      const originalDoc = { ...getDoc.get(f.docId) };
      assert.deepEqual(Object.values(originalDoc), parent.map(v => typeof v === 'number' ? BigInt(v) : v));
      if (tokenDefault === null) {
        assert.throws(() => omitTokens.run(f.id, f.docId, f.chunkIndex, f.text), /NOT NULL constraint failed: kb_chunks.tokenCount/);
      } else {
        omitTokens.run(f.id, f.docId, f.chunkIndex, f.text);
        assert.equal(read(f.docId)[0].tokenCount, 0);
        assert.equal(read(f.docId)[0].embedding, null);
      }
      const sibling = ['sibling', f.docId, 0, 'untouched', Buffer.from([1,2,3]), -1];
      putChunk.run(...sibling);
      const siblingRow = read(f.docId).find(r => r.id === 'sibling');
      const put = embedding => putChunk.run(f.id, f.docId, f.chunkIndex, f.text, embedding, f.tokenCount);
      const checkRows = embedding => {
        const rows = read(f.docId);
        assert.equal(rows.length, 2);
        assert.deepEqual(rows.find(r => r.id === f.id), {
          id: f.id, docId: f.docId, chunkIndex: f.chunkIndex, text: f.text, embedding, tokenCount: f.tokenCount,
        });
        assert.deepEqual(rows.find(r => r.id === 'sibling'), siblingRow);
        assert.deepEqual({ ...getDoc.get(f.docId) }, originalDoc);
      };

      // A BLOB column must preserve bytes even when the codec is required to reject them.
      const unknown = Buffer.from(f.blob); unknown.writeInt32LE(2, 4);
      const damaged = Buffer.from(f.blob); damaged[12] ^= 1;
      for (const embedding of [null, f.body, unknown, damaged, f.blob]) {
        put(embedding);
        checkRows(embedding);
        count.reads++;
      }

      put(f.body);
      if (f.valid) {
        // Model a failed two-row operation with a savepoint. This is a SQLite invariant,
        // not a claim that the old manager writes metadata in the same transaction.
        db.exec('SAVEPOINT attempt');
        put(f.blob);
        checkRows(f.blob);
        assert.throws(() => putChunk.run('orphan', 'missing', 0, 'x', null, 0), /FOREIGN KEY constraint failed/);
        db.exec('ROLLBACK TO attempt; RELEASE attempt');
        checkRows(f.body);
        count.rollbacks++;
        put(f.blob);
        checkRows(f.blob);
        count.replacements++;
      }

      // INSERT OR REPLACE on a parent deletes it first. Never refresh a cache this way.
      db.exec('SAVEPOINT parent_replace');
      putDoc.run(...parent);
      assert.equal(read(f.docId).length, 0);
      db.exec('ROLLBACK TO parent_replace; RELEASE parent_replace');
      checkRows(f.valid ? f.blob : f.body);
      count.parentReplaceCascades++;
      assert.deepEqual(db.prepare('PRAGMA foreign_key_check').all(), []);
      db.exec('COMMIT');
      checkRows(f.valid ? f.blob : f.body);
      count.commits++;
      assert.equal(db.prepare('DELETE FROM kb_documents WHERE id = ?').run(f.docId).changes, 1);
      assert.equal(read(f.docId).length, 0);
      assert.equal(getDoc.get(f.docId), undefined);
    }
    assert.equal(db.prepare('PRAGMA integrity_check').get().integrity_check, 'ok');
    assert.deepEqual(count, { path, tokenDefault, reads: 100, replacements: 15, rollbacks: 15, parentReplaceCascades: 20, commits: 20 });
    summary.push(count);
  } finally {
    db.close();
  }
}
console.log(JSON.stringify({ sqlite: summary, status: 'ok' }));
