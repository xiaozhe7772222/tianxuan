// Node 24. Only source bytes from a checkout of the pinned public tag. No archive or project data.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';

if (process.argv.length !== 3) throw Error('Usage: node verify.mjs /path/to/tianxuan-v0.46.0');
const root = realpathSync(process.argv[2]);
const spec = JSON.parse(readFileSync(new URL('./contract.json', import.meta.url), 'utf8'));
assert.equal(spec.source.tag, 'v0.46.0');
assert.equal(spec.source.commit, '4fd6a503b33ec1888824957bfdbbd71735716024');
const files = {};
for (const [name, oid] of Object.entries(spec.source.gitBlobs)) {
  const path = realpathSync(resolve(root, name));
  assert.ok(path.startsWith(root + sep), name);
  const bytes = readFileSync(path);
  const actual = createHash('sha1').update('blob ' + bytes.length + '\0').update(bytes).digest('hex');
  assert.equal(actual, oid, name);
  const short = name.split('/').at(-1);
  assert.ok(!(short in files), 'duplicate source ' + short);
  files[short] = bytes.toString('utf8');
}
assert.equal(Object.keys(files).length, 20);
for (const [file, refs] of Object.entries(spec.sourceLinks)) {
  const length = files[file].split('\n').length;
  for (const ref of refs) {
    for (const span of ref.split(' ')[0].split(',')) {
      const [first, end] = span.split('-').map(Number);
      assert.ok(first > 0 && first <= end && end <= length, file + ': ' + ref);
    }
  }
}

const { archive: a, metadata: m, registration: r } = spec;
const archive = files['WorkspaceArchive.kt'];
const manager = files['WorkspaceManager.kt'];
const index = files['WorkspaceProjectIndex.kt'];
const ui = files['WorkspaceImportDialog.kt'];
function includes(text, fragments) {
  for (const fragment of fragments) assert.ok(text.includes(fragment), fragment);
}
function number(text, name) {
  const match = text.match(new RegExp('const val ' + name + ' = ([0-9_]+)\\b'));
  assert.ok(match, name);
  return Number(match[1].replaceAll('_', ''));
}
function literal(text, name) {
  const match = text.match(new RegExp('const val ' + name + ' = "([^"]+)"'));
  assert.ok(match, name);
  return match[1];
}
function argumentsOf(text, dataClass) {
  const body = text.split('data class ' + dataClass + '(')[1].split('\n)')[0];
  return Array.from(body.matchAll(/\bval (\w+): (\w+)/g), x => [x[1], x[2]]);
}
function enumValues(name) {
  const body = manager.split('enum class ' + name + ' {')[1].split(/[;}]/)[0];
  return body.split(',').map(s => s.trim()).filter(Boolean);
}
includes(archive, [
  'MAX_ENTRY_BYTES = 1024L * 1024L * 1024L', 'MAX_TOTAL_BYTES = 4L * MAX_ENTRY_BYTES',
  'val compressed: Long = MAX_TOTAL_BYTES + 256L * 1024 * 1024',
  'zip.size() in 1..limits.entries', 'nameChars += entry.name.length',
  'nameChars <= 8L * 1024 * 1024', 'now - lastAt >= 80_000_000L',
  'fileName.endsWith("' + a.extension + '", ignoreCase = true)', 'zip.comment == FORMAT',
  'zip.setComment(FORMAT)', 'name.toByteArray().size <= MAX_PATH_BYTES',
  'parts.size <= MAX_DEPTH', 'parts.none { staging(it) || drive.containsMatchIn(it) }',
  'name.isNotBlank() && paths.add(name)', 'entry.size in 0..limits.perFile',
  'entry.size <= limits.total - total', 'entry.size == 0L && entry.crc == 0L',
  'bytes == entry.size && crc.value == entry.crc', 'Files.newOutputStream(it.toPath(), CREATE_NEW)',
  'attrs.isRegularFile && !excluded(file)', 'path.parent == root && path.fileName.toString() == UNLINKED',
  'filterNot { !tagged && it.name == "' + a.markers.externalMac + '" }',
  'tagged || children.isNotEmpty()', 'children.none { it.name == UNLINKED }',
]);
assert.equal(a.comment, literal(archive, 'FORMAT'));
assert.deepEqual(a.markers, {
  metadata: literal(index, 'METADATA'), unlink: literal(archive, 'UNLINKED'),
  legacyStage: literal(archive, 'LEGACY_STAGE'), stagePrefix: literal(archive, 'STAGE_PREFIX'),
  externalMac: '__MACOSX',
});
assert.deepEqual(a.limits, {
  entries: number(archive, 'MAX_ENTRIES'), perFileBytes: 1024 ** 3, totalBytes: 4 * 1024 ** 3,
  compressedBytes: 4 * 1024 ** 3 + 256 * 1024 ** 2, maxDepth: number(archive, 'MAX_DEPTH'),
  maxRawPathUtf8Bytes: number(archive, 'MAX_PATH_BYTES'), maxTotalRawNameUtf16Units: 8 * 1024 ** 2,
  progressThrottleNs: 80000000,
});
assert.deepEqual(a.projectArchiveSource, argumentsOf(manager, 'ProjectArchiveSource').map(([k]) => k));
assert.deepEqual(a.members.map(([key]) => key), ['name','isDirectory','size','crc','time','payload']);
includes(ui, ['arrayOf(' + a.pickerMime.map(x => JSON.stringify(x)).join(', ') + ')']);
includes(manager, ['DocumentsContract.createDocument(resolver, parentUri, "' + a.exportMime + '", fileName)',
  'WorkspaceEntity(safeName, directory.path, System.currentTimeMillis(), !existed)',
  'WorkspaceEntity(name, dir.path, dir.lastModified(), ownsDirectory = false)',
  'withContext(NonCancellable)', 'writeProjectTypeMetadata(directory, safeName, projectType, source)',
  'ProjectType.entries.firstOrNull { it.name == type }', 'File("' + r.sharedRoot + '")',
  '"' + r.linuxPrefix, '"' + r.sharedPrefix,
]);
assert.deepEqual(m.projectTypes, enumValues('ProjectType'));
assert.deepEqual(m.sources, enumValues('ProjectImportSource'));
assert.equal(m.maxMetadataUtf16Units, number(index, 'MAX_METADATA_CHARS'));
assert.equal(m.discoveryDepth, number(index, 'DISCOVERY_DEPTH'));
assert.equal(m.maxProjectNameUtf16Units, number(manager, 'MAX_PROJECT_NAME_LENGTH'));
assert.equal(m.maxProbeUtf16Units, 256 * 1024);
includes(index, ['MAX_PROBE_CHARS = 256 * 1024', 'ATOMIC_MOVE, REPLACE_EXISTING',
  '?.lineSequence()?.firstOrNull { it.startsWith("$key=") }', "?.substringAfter('=')?.trim()",
  'WorkspaceArchive.UNLINKED, "' + m.unlinkField + '=',
]);
const writer = index.split('writeMarker(directory, METADATA, "')[1].split('")')[0];
assert.ok(writer.endsWith('\\n'));
assert.deepEqual(writer.split('\\n').slice(0,-1).map(line => line.split('=')[0]), m.fields.map(([k]) => k));
assert.deepEqual(m.fields.map(([k]) => k), ['name','type','source','importedAt']);
const database = JSON.parse(files['57.json']).database;
assert.equal(database.version, r.roomVersion);
const table = database.entities.find(e => e.tableName === r.table);
assert.deepEqual(table.primaryKey, {autoGenerate:false,columnNames:r.primaryKey});
assert.deepEqual(table.fields.map(f => [f.columnName,f.affinity,f.notNull]), r.columns.map(([n,t]) => [n,t,true]));
assert.deepEqual(argumentsOf(files['WorkspaceEntity.kt'], 'WorkspaceEntity'), r.columns.map(([n,,t]) => [n,t]));
assert.deepEqual(argumentsOf(manager, 'WorkspaceProject').map(([n]) => n), r.workspaceProject);
includes(files['RuntimePathManager.kt'], ['File(appFilesDir, "linux-runtime")', 'File(baseDir, "workspace")']);
assert.equal(r.internalRoot, '<context.filesDir>/linux-runtime/workspace');
const tests = ['WorkspaceArchiveTest.kt', 'WorkspaceProjectIndexTest.kt'].map(f => files[f].match(/@Test fun /g).length);
assert.deepEqual(tests, [24,7]);
console.log(JSON.stringify({ sourceBlobs:Object.keys(files).length, archiveLimits:Object.keys(a.limits).length,
  metadataFields:m.fields.length, roomFields:r.columns.length, sourceTests:tests, status:'ok' }));
