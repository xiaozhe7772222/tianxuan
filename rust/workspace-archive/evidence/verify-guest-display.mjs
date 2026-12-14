// Node 24. Independent replay of synthetic source-locked guest-display and shared-hint decisions.
// Read only pinned public source and these checked-in fixtures.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-package-label.mjs');

const local = name => readFileSync(new URL(name, import.meta.url),'utf8').replaceAll('\r\n','\n');
const root = realpathSync(process.argv[2]);
const lock = JSON.parse(local('contract.json')).source;
assert.equal(lock.commit,'4fd6a503b33ec1888824957bfdbbd71735716024');
function pinned(name, blob) {
  const candidates = Object.keys(lock.gitBlobs).filter(path=>path.endsWith('/'+name));
  assert.equal(candidates.length,1);
  const [path] = candidates;
  assert.equal(lock.gitBlobs[path],blob);
  const real = realpathSync(resolve(root,path));
  assert.ok(real.startsWith(root+sep));
  const data = readFileSync(real);
  assert.equal(createHash('sha1').update('blob '+data.length+'\0').update(data).digest('hex'),blob);
  const lines = data.toString('utf8').split('\n');
  return (line,needle)=>assert.ok(lines[line-1].includes(needle),name+':'+line);
}
const manager = pinned('WorkspaceManager.kt','baf1abe5b45cf128c7129cf8973d58c9835b7173');
manager(494,'if (projectName == "sdcard") return@withContext true');
manager(495,'workspaceDao.findByName(projectName)?.path ?: return@withContext false');
manager(496,'runCatching { File(entityPath).canonicalPath }.getOrDefault(entityPath)');
manager(497,'runCatching { SHARED_STORAGE_ROOT.canonicalPath }.getOrDefault(SHARED_STORAGE_ROOT.absolutePath)');
manager(498,'canonical == sharedRoot || canonical.startsWith(sharedRoot + File.separator)');
manager(530,'candidate.absolutePath == root.absolutePath');
manager(531,'candidate.absolutePath.startsWith(root.absolutePath + File.separator)');
manager(554,'linuxPath = linuxPathFor(directory)');
manager(921,'val canonical = directory.canonicalFile');
manager(922,'val internal = pathManager.workspaceDir.canonicalFile');
manager(923,'val shared = SHARED_STORAGE_ROOT.canonicalFile');
manager(925,'isInside(internal, canonical) -> "/workspace/');
manager(926,'isInside(shared, canonical) -> "/sdcard/');
manager(927,'else -> error("目录不在可关联空间内")');
manager(928,"}.trimEnd('/')");
manager(953,'val SHARED_STORAGE_ROOT: File = File("/storage/emulated/0")');
const view = pinned('WorkspaceViewModel.kt','7fb56df6f3e8a4cafd38351258e00b75139e0862');
view(280,'workspaceManager.usesSharedStorage(it) && !hasSharedStorageAccess()');
const service = pinned('WorkspaceFileService.kt','3f55547820cbafe18beb61ec4bd5915cfeb0c6e8');
service(129,'entity.path == root.path && root.isDirectory && root.canRead()');
service(130,'linuxPathFor(root) !in setOf("/workspace", "/sdcard")');
service(170,'isInside(internal, canonical) -> "/workspace/');
service(171,'isInside(shared, canonical) -> "/sdcard/');
const tests = pinned('WorkspaceManagerTest.kt','f5a7bce536590c7dbb5873b4ee9e86efd040ff44');
tests(167,'assertEquals("/workspace/demo", proj?.linuxPath)');
tests(274,'assertEquals("/workspace/existing-source", project?.linuxPath)');
tests(545,'assertEquals("/workspace/projects/demo", ok.getOrNull()?.linuxPath)');

const fixture = local('guest-display.tsv');
assert.equal(createHash('sha256').update(fixture).digest('hex'),
  '0de90973e2f2c039a3889bc46458b33f29e92eeea4ab3b323ce83265483466ac');
const spelling = '/storage/emulated/0';
const inside = (key,base)=>key===base || key.startsWith(base+'/');
function valid(key) {
  return key==='!' || key==='/' || (key.startsWith('/') && !key.includes('\0') &&
    key.slice(1).split('/').every(s=>!['','.','..'].includes(s)));
}
function guest(d,i,s) {
  if (d==='!') return ['D','!D'];
  if (i==='!') return ['DI','!I'];
  if (s==='!') return ['DIS','!S'];
  if (inside(d,i)) return ['DIS','/workspace'+d.slice(i.length)];
  if (inside(d,s)) return ['DIS','/sdcard'+d.slice(s.length)];
  return ['DIS','!outside'];
}
function storage(name,lookup,stored,d,s) {
  if (name==='sdcard') return ['-','1'];
  if (lookup==='!') return ['Q','!Q'];
  if (lookup==='M') return ['Q','0'];
  assert.equal(lookup,'F');
  return ['QDS',inside(d==='!' ? stored : d, s==='!' ? spelling : s) ? '1' : '0'];
}
const required = new Set();
for (const d of ['/v/i','/v/i/app','/v/i/a/b','/v/i-old','/v/s','/v/s/pkg','/v/s/A/B',
  '/v/s2/pkg','/v/outside',spelling,spelling+'/demo',spelling+'1/demo','/v','/','/elsewhere','!'])
  for (const i of ['/v/i','/v','/v/s','/','!'])
    for (const s of ['/v/s',spelling,'/v','/','!'])
      required.add(['Alias','F','/v/s/stored',d,i,s].join('\t'));
for (const name of ['sdcard','SDCARD','sdcard ','/sdcard','demo',''])
  for (const lookup of ['F','M','!'])
    for (const d of ['/v/s/x','/v/i/x','!']) for (const s of ['/v/s','!'])
      required.add([name,lookup,spelling+'/x',d,'/v/i',s].join('\t'));
assert.equal(required.size,508);
const seen = new Set();
const totals = {cases:0,observations:0,workspace:0,sdcard:0,outside:0,D:0,I:0,S:0,
  hintTrue:0,hintFalse:0,lookupError:0,unresolved:0,positiveFallback:0,overlap:0};
const [header,...rows] = fixture.trimEnd().split('\n');
assert.equal(header,'name\tlookup\tstored\tdirectory\tinternal\tshared\tmapTrace\tguest\thintTrace\thint');
for (const row of rows) {
  const cells = row.split('\t');
  assert.equal(cells.length,10);
  const [name,lookup,stored,d,i,s] = cells;
  const key = cells.slice(0,6).join('\t');
  assert.ok(!seen.has(key),key);
  seen.add(key);
  required.delete(key);
  assert.ok([d,i,s].every(valid),key);
  const [mapTrace,label] = guest(d,i,s);
  const [hintTrace,hint] = storage(name,lookup,stored,d,s);
  assert.deepEqual(cells.slice(6),[mapTrace,label,hintTrace,hint],key);
  totals.cases++;
  totals.observations+=mapTrace.length+(hintTrace==='-'?0:hintTrace.length);
  if (label.startsWith('!')) totals[label.slice(1)]++;
  else totals[label.split('/')[1]]++;
  if (hint==='1') totals.hintTrue++;
  else if (hint==='0') totals.hintFalse++;
  else totals.lookupError++;
  if (hintTrace==='QDS' && (d==='!' || s==='!')) {
    totals.unresolved++;
    if (hint==='1') totals.positiveFallback++;
  }
  if (hintTrace==='QDS' && hint==='1' && label.startsWith('/workspace')) totals.overlap++;
}
assert.equal(required.size,0);
assert.deepEqual(totals,{cases:632,observations:3276,workspace:111,sdcard:79,outside:136,
  D:133,I:76,S:97,hintTrue:170,hintFalse:432,lookupError:30,
  unresolved:193,positiveFallback:40,overlap:29});
console.log(JSON.stringify({guestDisplay:totals,status:'ok'}));
