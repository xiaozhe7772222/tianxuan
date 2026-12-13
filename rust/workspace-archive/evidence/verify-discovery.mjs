// Node 24. Read only the fixed public-source checkout, synthetic fixtures and
// the previously verified JVM character table. Virtual keys are never opened.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-progress.mjs');

const local = name => readFileSync(new URL(name,import.meta.url),'utf8').replaceAll('\r\n','\n');
const root = realpathSync(process.argv[2]);
const pins = JSON.parse(local('contract.json')).source.gitBlobs;
function source(file) {
  const matches = Object.keys(pins).filter(path => path.endsWith('/' + file));
  assert.equal(matches.length, 1);
  const path = realpathSync(resolve(root, matches[0]));
  assert.ok(path.startsWith(root + sep));
  const bytes = readFileSync(path);
  assert.equal(createHash('sha1').update('blob ' + bytes.length + '\0').update(bytes).digest('hex'), pins[matches[0]]);
  return bytes.toString('utf8');
}
const index = source('WorkspaceProjectIndex.kt');
for (const text of ['DISCOVERY_DEPTH = 3', 'MAX_METADATA_CHARS = 8192',
  'sequenceOf(preferred, dir.name)', 'it != "sdcard" && validName(it) && it !in used',
  'it.startsWith(dir.path + File.separator)', 'parent.listFiles().orEmpty().sortedBy { it.name }',
  'runCatching { dir.canonicalFile != dir }.getOrDefault(true)', 'WorkspaceArchive.hasPendingImport(dir)',
  'if (field(dir, "type") != null)', 'add(dir, field(dir, "name"))', 'depth < DISCOVERY_DEPTH',
  'else if (depth == 1)', 'scan(base, 1)']) assert.ok(index.includes(text), text);
const manager = source('WorkspaceManager.kt');
for (const text of ['File(it.path).canonicalPath', 'existing.map { it.name }.toSet(), ::isValidProjectName',
  'if (workspaceDao.findByName(name) == null)', 'WorkspaceEntity(name, dir.path, dir.lastModified(), ownsDirectory = false)',
  'if (entity.ownsDirectory && directory.exists())', 'WorkspaceProjectIndex.unlink(directory)']) {
  assert.ok(manager.includes(text), text);
}
assert.ok(source('WorkspaceArchive.kt').includes('directory.list()?.any(::staging) != false'));

const table = new Uint8Array(65536);
for (const m of local('../src/name_units.rs').matchAll(/^\s*\(0x([0-9a-f]{4}), 0x([0-9a-f]{4})\),$/gm)) {
  table.fill(1,parseInt(m[1],16),parseInt(m[2],16)+1);
}
function usable(name, used) {
  if (!name || name === 'sdcard' || name.length > 64 || used.has(name)) return false;
  for (let i=0; i<name.length; i++) {
    if (!table[name.charCodeAt(i)] && !(i > 0 && '._-'.includes(name[i]))) return false;
  }
  return true;
}
function field(hex, key) {
  if (!hex) return undefined;
  assert.match(hex,/^(?:[a-f0-9]{4})+$/);
  const text = hex.slice(0,8192*4).replace(/[a-f0-9]{4}/g,h => String.fromCharCode(parseInt(h,16)));
  const first = text.split(/[\r\n]/).find(line => line.startsWith(key+'='));
  return first?.slice(key.length+1).replace(/^[\u0009-\u000d\u001c-\u0020\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+|[\u0009-\u000d\u001c-\u0020\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+$/g,'');
}
const raw = local('discovery.tsv');
assert.equal(createHash('sha256').update(raw).digest('hex'),
  'cf8ff041463279be6c94cea3270d61ac25e4d9dfcdc0a5e3d679c5a5cb28a8af');
const fields = cell => cell === '-' ? [] : cell.split(',');
let nodes = 0, noCandidates = 0, additions = 0;
const ids = new Set();
for (const line of raw.trimEnd().split('\n').slice(1)) {
  const [id, available, entries, known, names, expected, count] = line.split('\t');
  assert.ok(!ids.has(id));
  ids.add(id);
  const paths = new Set(fields(known)), used = new Set(fields(names));
  const rows = new Map(), children = new Map(), result = [];
  for (const item of fields(entries)) {
    const [kind,key,hex] = item.split(':');
    const cut = key.lastIndexOf('/');
    const parent = cut < 0 ? '' : key.slice(0,cut);
    assert.ok(!rows.has(key),id);
    rows.set(key,{kind,hex,leaf:key.slice(cut+1)});
    if (!children.has(parent)) children.set(parent,[]);
    children.get(parent).push(key);
    nodes++;
  }
  function scan(parent, depth) {
    let blocked = false;
    // Sibling keys have a common prefix. Default JS order compares UTF-16 units.
    for (const key of (children.get(parent) ?? []).sort()) {
      const {kind,leaf} = rows.get(key);
      if (!['D','Q','F'].includes(kind) || leaf.startsWith('.') || leaf === 'sdcard') continue;
      const inside = children.get(key) ?? [];
      if (paths.has(key) || kind === 'Q' || inside.some(k => {
        const name = rows.get(k).leaf;
        return name === '.tianxuan-unlinked-project' || name === '.tianxuan-import-staging' ||
          name.startsWith('.tianxuan-import-staging-');
      })) {
        blocked = true;
        continue;
      }
      const marker = rows.get(key+'/.tianxuan-project.properties');
      const hex = marker?.kind === 'M' ? marker.hex : undefined;
      const marked = field(hex,'type') !== undefined;
      if (marked) {
        blocked = true;
      } else if (depth < 3 && kind !== 'F' && scan(key,depth+1)) {
        blocked = true;
        continue;
      } else if (depth !== 1) {
        continue;
      }
      const name = [marked ? field(hex,'name') : undefined,leaf].find(s => usable(s,used));
      if (!name || [...paths].some(k => k.startsWith(key+'/'))) continue;
      paths.add(key);
      used.add(name);
      result.push(name+'='+key);
    }
    return blocked;
  }
  if (available === '1') scan('',1);
  assert.equal(result.join(',') || '-', expected, id);
  assert.equal(result.length,Number(count),id);
  if (!result.length) noCandidates++;
  additions += result.length;
}
assert.deepEqual([ids.size,nodes,noCandidates,additions],[144,575,55,119]);
console.log(JSON.stringify({syntheticSnapshots:ids.size,nodes,noCandidates,additions,status:'ok'}));
