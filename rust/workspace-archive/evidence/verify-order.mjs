// Node 24. Independent replay of synthetic source-locked listProjects comparison keys and stable order.
// Read only pinned public source and these checked-in fixtures.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-observe.mjs');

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
manager(151,'dropParentDirectories(entities).mapNotNull { runCatching { projectFromEntity(it) }.getOrNull() }');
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
manager(169,'dropParentDirectories(all)');
manager(170,'.sortedBy { it.name.lowercase() }');
manager(171,'.mapNotNull { runCatching { projectFromEntity(it) }.getOrNull() }');
const entity = pinned('WorkspaceEntity.kt','4767fe96a6a1f4f50f027061cef482a6e6b1e8a7');
entity(14,'@PrimaryKey val name: String');
entity(26,'SELECT * FROM workspaces ORDER BY createdAt ASC');
entity(27,'suspend fun listAll(): List<WorkspaceEntity>');
entity(32,'@Insert(onConflict = OnConflictStrategy.REPLACE)');
const repository = pinned('PersistenceRepositories.kt','fdad250f3443d59d46b2cb8b7580da1f9f0bc5a1');
repository(217,'override suspend fun listAll() = dao.listAll()');
repository(218,'override suspend fun findByName(name: String) = dao.findByName(name)');
repository(219,'override suspend fun upsert(workspace: WorkspaceEntity) = dao.upsert(workspace)');

const ranges = local('../src/order_ranges.rs');
const lower = [...ranges.matchAll(/^    \((0x[0-9a-f]+), (0x[0-9a-f]+), ([12]), (-?\d+)\),$/gm)];
const cased = [...ranges.matchAll(/^    \((0x[0-9a-f]+), (0x[0-9a-f]+)\),$/gm)];
assert.equal(lower.length,181);
assert.equal(cased.length,148);
const limit=0x110000;
const delta=new Int32Array(limit);
const member=new Uint8Array(limit);
let last=-1;
for (const item of lower) {
  const [first,end,step,diff]=item.slice(1).map(Number);
  assert.ok(first>last && first<=end && end<limit && (end-first)%step===0 && diff!==0);
  last=end;
  for (let cp=first;cp<=end;cp+=step) delta[cp]=diff;
}
last=-1;
for (const item of cased) {
  const [first,end]=item.slice(1).map(Number);
  assert.ok(first>last && first<=end && end<limit);
  last=end;
  member.fill(1,first,end+1);
}
// Do not rely on the installed JS engine's Unicode table or default casing.
const simple = cp=>cp===0x130?'i\u0307':String.fromCodePoint(cp+delta[cp]);
const digest = createHash('sha256');
const buf = Buffer.alloc(6);
let changes=0, members=0, expansions=0;
for (let cp=0;cp<limit;cp++) {
  const result = simple(cp);
  assert.ok(result.length>=1 && result.length<=2);
  if (result!==String.fromCodePoint(cp)) changes++;
  if (result.length===2 && result.codePointAt(0)<=0xffff) expansions++;
  members+=member[cp];
  buf[0]=member[cp];
  buf[1]=result.length;
  for(let i=0;i<result.length;i++) buf.writeUInt16BE(result.charCodeAt(i),2+2*i);
  digest.update(buf.subarray(0,2+2*result.length));
}
assert.deepEqual([changes,members,expansions],[1433,4251,1]);
assert.equal(digest.digest('hex'),'2fd2bb9199029903d821691da37f1f649dbb882b2522c4a1e5a98eab835af51b');
function scenarios() {
  const selected = [
    ['Zulu','alpha','Alpha','ALPHA','aLpha','zulu'],
    ['0','01','1','2','20','10','11','+2','02'],
    ['I','i','İ','i\u0307','ı','I\u0307','İa','iA','IZ','İZ'],
    ['ß','ss','SS','ẞ','ẞa','ssa','ﬃ','FFI'],
    ['A','a',' a ','a ',' a','A.','a_','A-','a','b'],
    ['Å','å','A\u030a','a\u030a','Ä','ä','aa','äa','İ\u0307'],
    ['Σ','σ','ς','ΣΣ','Σς','Σσ','ΟΣ','οσ','ος','Ος','ΟΣΑ','ΟσΑ'],
    ['AΣ','aς','aσ','AΣA','A.Σ','A-Σ','A_Σ','A1Σ','A Σ','AΣ\u0301'],
    ['𐐀','𐐨','\ue000','\uffff','\udfff','\ud800','\udc00','\ud801','😀','a','A'],
    ['K','Ｋ','Ｋa','ｋ','K','k','Å','Kelvin','KELVIN','kelvin'],
    ['sdcard','SDCARD','.local','/','..','_','\u0000','', 'a\u0000','a\u0000A'],
    ['北京','東京','한글','Ω','δ','Ａ','A','á','z','Z','中文','日本語'],
    ['A'.repeat(65),'A'.repeat(64),'a'.repeat(64),'a'.repeat(64)+'b','a'.repeat(128),'Z'],
    ['\u1c89','\u1c8a','\ua7cb','\u0264','\ua7cc','\ua7cd','\u03f4','Θ','θ'],
    ['𞤀','𞤢','𐕰','𐖗','Ა','ა','Ꭰ','ꭰ','Ꙁ','ꙁ'],
    ['\ud800A','\ud800a','\udfffA','\udfffa','\ud800\udfffA','\ud800\udfffa','�'],
  ];
  const names = [], lookup = new Map();
  function add(name) {
    if(!lookup.has(name)) {lookup.set(name,names.length);names.push(name);}
    return lookup.get(name);
  }
  const batches = new Map();
  const insert = ids=>batches.set(ids.join(',')||'-',ids);
  insert([]);
  for (const group of selected) {
    const ids=[...new Set(group.map(add))];
    insert(ids);
    insert([...ids].reverse());
    for(let k=1;k<ids.length;k++) insert([...ids.slice(k),...ids.slice(0,k)]);
  }
  const parts = [
    '','a','Z','Σ','Ο','ς','1','A1','1A','A ',' A','A-','-A','A_','_A','A.','.A',
    "A'","'A",'a\u0301','\u0301A','\u0345','\u02b0','\u2160','\u24b6','前','İ','𐐀','𞤀',
    '𝓐','😀','A😀','\ud800','\udfff','\u0000','A\u200d','\u200dA','\u200b','\u2019','\u00ad'
  ];
  for (const left of parts) {
    const row=parts.map(right=>add(left+'Σ'+right));
    insert(row);
    insert([...row].reverse());
  }
  for (const name of ['Σ','AΣ','𐐀','\ud800','']) insert([add(name)]);
  const all=names.map((_,i)=>i);
  insert(all);
  insert([...all].reverse());
  return {names,batches:[...batches.values()]};
}

const stats={keys:0,contextual:0,finalSigma:0,ordinarySigma:0,batches:0,orderedRows:0};
function keyFor(name,observed) {
  const hasSigma=name.includes('Σ');
  assert.equal(observed!=='-',hasSigma);
  if (!hasSigma) return Array.from(name,c=>simple(c.codePointAt(0))).join('');
  stats.contextual++;
  const boundaries=observed.split(',').map(Number);
  assert.equal(boundaries[0],0);
  assert.equal(boundaries.at(-1),name.length);
  const valid=new Set([name.length]);
  for (let i=0;i<name.length;) {
    valid.add(i);
    i+=name.codePointAt(i)>65535?2:1;
  }
  let result='';
  for (let i=1;i<boundaries.length;i++) {
    const lo=boundaries[i-1], hi=boundaries[i];
    assert.ok(lo<hi && valid.has(hi));
    const word=Array.from(name.slice(lo,hi),c=>c.codePointAt(0));
    for (const [pos,cp] of word.entries()) {
      if (cp===0x03a3) {
        const found = ch=>member[ch]===1;
        if (word.slice(0,pos).some(found) && !word.slice(pos+1).some(found)) {
          stats.finalSigma++;
          result+='ς';
          continue;
        }
        stats.ordinarySigma++;
      }
      result+=simple(cp);
    }
  }
  return result;
}
const hex=text=>Buffer.from(text,'utf16le').swap16().toString('hex')||'-';
const fixture=local('order.tsv');
assert.equal(createHash('sha256').update(fixture).digest('hex'),
  '87ebc27c0b9c96e276605ee5610efb15f460bd96f445bb638f665b692e2332c5');
const {names,batches}=scenarios();
const [header,...lines]=fixture.trimEnd().split('\n');
assert.equal(header,'kind\tid\tinput\tboundaries\texpected');
assert.equal(lines.length,names.length+batches.length);
const keys=names.map((name,id)=>{
  const cols=lines[id].split('\t');
  assert.equal(cols.length,5);
  assert.deepEqual(cols.slice(0,3),['K',String(id),hex(name)]);
  const key=keyFor(name,cols[3]);
  assert.equal(hex(key),cols[4],'key '+id);
  stats.keys++;
  return key;
});
for (const [id,batch] of batches.entries()) {
  const rows=batch.map((entry,slot)=>({slot,key:keys[entry]}));
  // JS relational string comparison uses UTF-16 units; default locale
  // collation, numeric sorting, normalization and case folding would differ.
  rows.sort((a,b)=>a.key===b.key?0:a.key<b.key?-1:1);
  const result=rows.map(item=>item.slot).join(',')||'-';
  assert.deepEqual(lines[names.length+id].split('\t'),['B',String(id),batch.join(',')||'-','-',result]);
  stats.batches++; stats.orderedRows+=rows.length;
}
assert.deepEqual(stats,{keys:1734,contextual:1604,finalSigma:353,ordinarySigma:1330,batches:252,orderedRows:8239});
console.log(JSON.stringify({listProjectsOrder:stats,positions:limit,changes,members,expansions,
  sourceKotlin:'2.4.21',fixtureKotlin:'2.3.20',fixtureJre:21,status:'ok'}));
