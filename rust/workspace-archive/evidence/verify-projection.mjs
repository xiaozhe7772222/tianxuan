// Node 24: synthetic two-pass observations and pinned public source only.
// No virtual key is treated as a filesystem path.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-discovery.mjs');

const root = realpathSync(process.argv[2]);
const local = file => readFileSync(new URL(file, import.meta.url),'utf8').replaceAll('\r\n','\n');
const pins = JSON.parse(local('contract.json')).source.gitBlobs;
function source(name) {
  const matches = Object.keys(pins).filter(k => k.endsWith('/'+name));
  assert.equal(matches.length,1);
  const path = realpathSync(resolve(root,matches[0]));
  assert.ok(path.startsWith(root+sep));
  const bytes = readFileSync(path);
  assert.equal(createHash('sha1').update('blob '+bytes.length+'\0').update(bytes).digest('hex'),pins[matches[0]]);
  return bytes.toString('utf8');
}
const manager = source('WorkspaceManager.kt');
const body = manager.slice(manager.indexOf('private fun dropParentDirectories('), manager.indexOf('suspend fun createProject('));
let position = 0;
for (const anchor of ['val live = entities.filter { File(it.path).isDirectory }',
  'val projectPaths = live', 'runCatching { File(it.path).canonicalPath }.getOrNull()',
  '.toSet()', 'return live.filter { entity ->', 'runCatching { File(entity.path).canonicalPath }.getOrNull()',
  '?: return@filter true', 'projectPaths.none { otherPath ->',
  'otherPath != entityCanonical && otherPath.startsWith(entityCanonical + File.separator)']) {
  const at = body.indexOf(anchor,position);
  assert.ok(at >= position,anchor);
  position = at + anchor.length;
}
for (const text of ['dropParentDirectories(entities).mapNotNull', 'dropParentDirectories(all)',
  'check(workspaceDao.findByName(safeName) == null)', 'check(!duplicate)',
  'File(directory, UNLINKED_MARKER).delete()', 'storage == WorkspaceStorage.INTERNAL && !existed',
  'if (entity.ownsDirectory && directory.exists())', 'WorkspaceProjectIndex.unlink(directory)',
  'workspaceDao.delete(name)', 'Files.notExists(old.toPath(), NOFOLLOW_LINKS)',
  'if (!directory.isDirectory || WorkspaceArchive.hasPendingImport(directory)) return null']) {
  assert.ok(manager.includes(text),text);
}
const workspaces = JSON.parse(source('57.json')).database.entities.find(row => row.tableName==='workspaces');
assert.deepEqual(workspaces.primaryKey.columnNames,['name']);
assert.deepEqual(workspaces.fields.map(f=>f.columnName),['name','path','createdAt','ownsDirectory']);
assert.deepEqual(workspaces.indices ?? [],[]);
const entity = source('WorkspaceEntity.kt');
for (const text of ['@PrimaryKey val name: String','val ownsDirectory: Boolean = true',
  'ORDER BY createdAt ASC','@Insert(onConflict = OnConflictStrategy.REPLACE)']) assert.ok(entity.includes(text),text);

const raw = local('projection.tsv');
assert.equal(createHash('sha256').update(raw).digest('hex'),
  '06b1e6c3f9235d9ebc26e368f3e97e350be2c5a0abb1238265503b9bcb27d8a4');
const totals = {cases:0,rows:0,probes:0,retained:0,empty:0,notDirectory:0,ancestor:0,unresolved:0};
const ids = new Set();
for (const line of raw.trimEnd().split('\n').slice(1)) {
  const [id,observations,probes,retained] = line.split('\t');
  assert.ok(!ids.has(id));
  ids.add(id);
  const rows = observations==='-' ? [] : observations.split(',');
  const trace = rows.map((_,i)=>'D'+i);
  const live = [];
  for (const [index,item] of rows.entries()) {
    if (item==='X') { totals.notDirectory++; continue; }
    const [first,second=first] = item.split('>');
    live.push({index,first,second});
  }
  const known = new Set();
  for (const {index,first} of live) {
    trace.push('C'+index);
    if (first!=='?') known.add(first);
  }
  const selected = [];
  for (const {index,second} of live) {
    trace.push('F'+index);
    if (second==='?') totals.unresolved++;
    else if ([...known].some(p=>p!==second && p.startsWith(second+'/'))) {
      totals.ancestor++;
      continue;
    }
    selected.push(index);
  }
  assert.equal(trace.join(',')||'-',probes,id);
  assert.equal(selected.join(',')||'-',retained,id);
  totals.cases++;
  totals.rows+=rows.length;
  totals.probes+=trace.length;
  totals.retained+=selected.length;
  if (!selected.length) totals.empty++;
}
assert.deepEqual([totals.cases,totals.rows,totals.probes,totals.retained,totals.empty],[232,555,1513,398,12]);
assert.equal(totals.rows,totals.notDirectory+totals.ancestor+totals.retained);
console.log(JSON.stringify({registryProjection:totals,status:'ok'}));
