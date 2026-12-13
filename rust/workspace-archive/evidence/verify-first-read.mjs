// Node 24. Independent replay of synthetic source-locked first read into virtual discovery.
// Read only pinned public source and these checked-in fixtures.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-list.mjs');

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
manager(154,'suspend fun listProjects(): List<WorkspaceProject>');
manager(155,'val all = registrations.withLock');
manager(156,'pathManager.workspaceDir.mkdirs()');
manager(157,'val existing = workspaceDao.listAll()');
manager(158,'val knownPaths = existing.mapNotNull { runCatching { File(it.path).canonicalPath }.getOrNull() }.toSet()');
manager(159,'WorkspaceProjectIndex.discover(');
manager(160,'knownPaths, existing.map { it.name }.toSet(), ::isValidProjectName');
manager(162,'additions.forEach { (name, dir) ->');
manager(163,'if (workspaceDao.findByName(name) == null)');
manager(164,'workspaceDao.upsert(WorkspaceEntity(name, dir.path, dir.lastModified(), ownsDirectory = false))');
manager(167,'workspaceDao.listAll()');
const index = pinned('WorkspaceProjectIndex.kt','c2ad8059325b70531e9c348dc9ef7f6d697e2cc9');
index(86,'val base = root.canonicalFile');
index(88,'val paths = registeredPaths.toMutableSet()');
index(89,'val used = registeredNames.toMutableSet()');
index(94,'if (paths.any { it.startsWith(dir.path + File.separator) }) return');
index(103,'for (dir in parent.listFiles().orEmpty().sortedBy { it.name })');
index(107,'if (dir.path in paths || Files.exists(dir.resolve(WorkspaceArchive.UNLINKED)');
index(123,'scan(base, 1)');
const entity = pinned('WorkspaceEntity.kt','4767fe96a6a1f4f50f027061cef482a6e6b1e8a7');
entity(14,'@PrimaryKey val name: String');
entity(15,'val path: String');
entity(16,'val createdAt: Long');
entity(18,'val ownsDirectory: Boolean = true');
entity(26,'SELECT * FROM workspaces ORDER BY createdAt ASC');
entity(27,'suspend fun listAll(): List<WorkspaceEntity>');

const trees=new Map(local('discovery.tsv').trimEnd().split('\n').slice(1)
  .map(line=>{ const [id,...rest]=line.split('\t');return [id,rest]; }));
assert.equal(trees.size,144);
const fixture=local('first-read.tsv');
assert.equal(createHash('sha256').update(fixture).digest('hex'),
  'ae869e877b7ddfaa7cf4b12b8d9ec28b83ac4325409c560cdcae5afdafb1dbbd');

const split = cell=>cell==='-'?[]:cell.split(',');
const child = (root,key)=>(root==='/'?'':root)+'/'+key;
function scenarios(trees) {
  const cases=new Set();
  function add(group,id,root,mode,rows) {
    const entries=rows.map(([name,key])=>name+'='+key).join(',')||'-';
    cases.add([group,id,root,mode,entries].join('\t'));
  }
  const roots=['/v/space','/','/虚拟/作业'];
  for (const [id,[listed,,known,names]] of trees) {
    const registered=split(known), reserved=split(names);
    for (const root of roots.slice(0,2)) {
      const rows=Array.from({length:Math.max(registered.length,reserved.length)},(_,i)=>
        [reserved[i]??'.old'+i,registered[i]==null?'!':child(root,registered[i])]);
      add('M',id,root,listed==='1'?'Y':'N',rows);
    }
  }
  const variants=[
    ['same-name-first-win',['Old','Alias','a','b','z','alias',' Alias ','sdcard'],
      ['A','A/a','A/a/ghost','A/ab','B','B/b','ghost','a/a','X/A']],
    ['registered-missing-descendant',['Old','app','apple','x','App',' app ','sdcard'],
      ['app','app/child','apple','appX','apple/child','xy/child','x','APP']],
    ['source-conflict-fallback',['Old','demo','path','local','Demo',' demo ',''],
      ['repos','repos/path','repos/path/old','repo','repos2/path','local','local2']],
    ['literal-backslash',['alias','dir\\literal','Alias','_'],
      ['team/dir\\literal','team/dir/literal','team/dir\\literal/old','team','bad\\raw']],
  ];
  for (const root of roots) {
    for (const [id,names,keys] of variants) {
      const observations=['!',root,root+'Sibling/app','/v',...keys.map(k=>child(root,k))];
      for(const name of names) for(const key of observations) add('A',id,root,'Y',[[name,key]]);
    }
    const id='same-name-first-win';
    const keys=['!',root,root+'Sibling/A',child(root,'A'),child(root,'A/a'),child(root,'B/b')];
    for (const a of keys) for (const b of keys) {
      add('D',id,root,'Y',[['Alias',a],['Other',b],['Third',a],['z','!']]);
      add('D',id,root,'Y',[['Alias',a],['Alias',b],['b',b],['Alias','!']]);
    }
  }
  for (const root of [...roots,'!']) for(const mode of ['R','Y','L','N']) {
    const candidate=child(root==='!'?'/v/space':root,'repos/path');
    for(const rows of [[],[['demo','!']],[['path',candidate]],
        [['demo',candidate],['demo','!'],['Other',candidate]]]) {
      add('E','source-conflict-fallback',root,mode,rows);
    }
  }
  return [...cases];
}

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

// Re-evaluate discovery against the *absolute* set, independent of the
// relative-key projection in Rust. No path in this set is ever opened.
function discover(id,base,canonical,names) {
  const entries=trees.get(id)[1];
  const paths=new Set(canonical), used=new Set(names);
  const rows = new Map(), children = new Map(), result = [];
  for (const item of split(entries)) {
    const [kind,key,hex] = item.split(':');
    const cut = key.lastIndexOf('/');
    const parent = cut < 0 ? '' : key.slice(0,cut);
    assert.ok(!rows.has(key),id);
    rows.set(key,{kind,hex,leaf:key.slice(cut+1)});
    if (!children.has(parent)) children.set(parent,[]);
    children.get(parent).push(key);
  }
  function scan(parent, depth) {
    let blocked = false;
    // Sibling keys have a common prefix. Default JS order compares UTF-16 units.
    for (const key of (children.get(parent) ?? []).sort()) {
      const {kind,leaf} = rows.get(key);
      if (!['D','Q','F'].includes(kind) || leaf.startsWith('.') || leaf === 'sdcard') continue;
      const inside = children.get(key) ?? [];
      if (paths.has(child(base,key)) || kind === 'Q' || inside.some(k => {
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
      if (!name || [...paths].some(k => k.startsWith(child(base,key)+'/'))) continue;
      paths.add(child(base,key));
      used.add(name);
      result.push(name+'='+key);
    }
    return blocked;
  }
  scan('',1);
  return result;
}

const joined = xs=>[...xs].join(',')||'-';
const stats={cases:0,rows:0,calls:0,canonicalCalls:0,failedLookups:0,ok:0,emitted:0,
  reservations:0,empty:0,nullRoots:0,read:0,root:0,listing:0,uniqueNames:0,
  canonicalKeys:0,descendantKeys:0,identicalNames:0,identicalCanonical:0,
  scope:{inside:0,root:0,outside:0,unknown:0}};
function replay([group,id,base,mode,prior]) {
  const records=split(prior).map(pair=>pair.split('='));
  const trace=['D'], keys=new Map(),names=new Map();
  const finish=(status,result=[])=>{
    stats.calls+=trace.length;
    return [joined(trace),joined(keys.values()),joined(names.values()),status,joined(result),String(result.length)];
  };
  stats.cases++;
  stats.rows+=records.length;
  if (mode==='R') { stats.read++; return finish('!read'); }
  for (const [i,[name,key]] of records.entries()) {
    trace.push('C'+i);
    stats.canonicalCalls++;
    if (key==='!') stats.failedLookups++;
    else if(!keys.has(key)) keys.set(key,i);
    if (!names.has(name)) names.set(name,i);
  }
  trace.push('B');
  if (base==='!') { stats.root++; return finish('!root'); }
  trace.push('L');
  if (mode==='L') { stats.listing++; return finish('!listing'); }
  const out=mode==='N'?[]:discover(id,base,keys.keys(),names.keys());
  if (group==='M') assert.equal(joined(out),trees.get(id)[4],id);
  stats.ok++;
  stats.reservations+=records.length;
  stats.emitted+=out.length;
  if (!out.length) stats.empty++;
  if (mode==='N') stats.nullRoots++;
  stats.uniqueNames+=names.size;
  stats.canonicalKeys+=keys.size;
  stats.identicalNames+=records.length-names.size;
  stats.identicalCanonical+=records.filter(([,key])=>key!=='!').length-keys.size;
  const inside=key=>key!==base && key.startsWith(child(base,''));
  stats.descendantKeys+=[...keys.keys()].filter(inside).length;
  for(const [,key] of records) {
    stats.scope[key==='!'?'unknown':key===base?'root':inside(key)?'inside':'outside']++;
  }
  return finish('ok',out);
}
const cases=scenarios(trees);
const [header,...rows]=fixture.trimEnd().split('\n');
assert.equal(header,'group\ttree\troot\tmode\trows\ttrace\tcanonicalRows\tnameRows\tresult\tcandidates\tcount');
assert.equal(cases.length,1471);
assert.equal(rows.length,cases.length);
for(const [i,code] of cases.entries()) {
  const fields=code.split('\t');
  assert.deepEqual(rows[i].split('\t'),[...fields,...replay(fields)],code);
}
assert.deepEqual(stats,{cases:1471,rows:1985,calls:6334,canonicalCalls:1965,
  failedLookups:484,ok:1431,emitted:2248,reservations:1935,empty:197,nullRoots:14,
  read:16,root:12,listing:12,uniqueNames:1713,canonicalKeys:1247,descendantKeys:955,
  identicalNames:222,identicalCanonical:216,scope:{inside:1101,root:186,outside:176,unknown:472}});
console.log(JSON.stringify({firstReadDiscovery:stats,sourceKotlin:'2.4.21',fixtureKotlin:'2.3.20',fixtureJre:21,status:'ok'}));
