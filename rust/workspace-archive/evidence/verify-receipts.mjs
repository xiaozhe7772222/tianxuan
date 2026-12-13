// Node 24. Independent replay of synthetic source-locked candidate recheck receipts.
// Read only pinned public source and these checked-in fixtures.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-first-read.mjs');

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
manager(146,'private val registrations = Mutex()');
manager(155,'val all = registrations.withLock');
manager(157,'val existing = workspaceDao.listAll()');
manager(162,'additions.forEach { (name, dir) ->');
manager(163,'if (workspaceDao.findByName(name) == null)');
manager(164,'workspaceDao.upsert(WorkspaceEntity(name, dir.path, dir.lastModified(), ownsDirectory = false))');
manager(167,'workspaceDao.listAll()');
manager(169,'dropParentDirectories(all)');
const index = pinned('WorkspaceProjectIndex.kt','c2ad8059325b70531e9c348dc9ef7f6d697e2cc9');
index(86,'val base = root.canonicalFile');
index(87,'val additions = linkedMapOf<String, File>()');
index(95,'additions[name] = dir');
index(124,'return additions');
const entity = pinned('WorkspaceEntity.kt','4767fe96a6a1f4f50f027061cef482a6e6b1e8a7');
entity(14,'@PrimaryKey val name: String');
entity(15,'val path: String');
entity(16,'val createdAt: Long');
entity(18,'val ownsDirectory: Boolean = true');
entity(26,'SELECT * FROM workspaces ORDER BY createdAt ASC');
entity(27,'suspend fun listAll(): List<WorkspaceEntity>');
entity(29,'SELECT * FROM workspaces WHERE name = :name LIMIT 1');
entity(30,'suspend fun findByName(name: String): WorkspaceEntity?');
entity(32,'@Insert(onConflict = OnConflictStrategy.REPLACE)');
entity(33,'suspend fun upsert(workspace: WorkspaceEntity)');
const repository=pinned('PersistenceRepositories.kt','fdad250f3443d59d46b2cb8b7580da1f9f0bc5a1');
repository(35,'interface WorkspaceRepository');
repository(215,'class RoomWorkspaceRepository(private val dao: WorkspaceDao) : WorkspaceRepository');
repository(217,'override suspend fun listAll() = dao.listAll()');
repository(218,'override suspend fun findByName(name: String) = dao.findByName(name)');
repository(219,'override suspend fun upsert(workspace: WorkspaceEntity) = dao.upsert(workspace)');

const prior=local('first-read.tsv');
assert.equal(createHash('sha256').update(prior).digest('hex'),
  'ae869e877b7ddfaa7cf4b12b8d9ec28b83ac4325409c560cdcae5afdafb1dbbd');
const fixture=local('receipts.tsv');
assert.equal(createHash('sha256').update(fixture).digest('hex'),
  'bdf312f5fb80305c59db80b97ba22416d200430381fe39c0b2567a15c55f689c');

const first=prior.trimEnd().split('\n').slice(1).map(line=>line.split('\t'));
const split=cell=>cell==='-'?[]:cell.split(',');
function inputs(){
  const cases=new Set();
  function add(i,states,second) {
    const entry=first[i-1];
    if(entry[8]!=='ok' || Number(entry[10])!==states.length) throw Error('invalid fixture id');
    if(/[;:\t]/.test(entry[9]))throw Error('ambiguous synthetic pair');
    cases.add([i,states||'-',second].join('\t'));
  }
  // Replay every successful first-read outcome, including all null listings.
  first.forEach((c,i)=>{if(c[8]==='ok')add(i+1,'S'.repeat(Number(c[10])),'A');});
  for(const second of 'EABT'){
    add(9,'',second);
    const states='HQMUZNPS';
    for(const a of states)for(const b of states)for(const c of states)add(77,a+b+c,second);
    for(const i of [95,96]){
      for(const mix of ['HHHHHH','HZHNSP','PSNHZH']) add(i,mix,second);
      for(let j=0;j<6;j++)for(const fault of 'QMU')add(i,'S'.repeat(j)+fault+'Z'.repeat(5-j),second);
    }
  }
  return [...cases];
}

const stats={cases:0,events:0,finds:0,found:0,missing:0,modified:0,
  upserts:0,returned:0,reads:0,empty:0,loaded:0,rows:0,notReached:0,
  thrown:{lookup:0,modified:0,upsert:0,second:0},
  afterReturn:{lookup:0,modified:0,upsert:0,second:0}};
const times = {U:-17n,N:-(2n**63n),P:2n**63n-1n,Z:0n,S:1700000000123n};
const old='旧:/v/prior:'+times.N+':1', a='Alias:/other/replaced:7:0', b='alias:/other/second:7:1';
const independent={E:[],A:[old,a,b],B:[old,b,a]};

function replay([id,profiles,second]) {
  const [, ,base,,,,,,result,pairs,count]=first[Number(id)-1];
  assert.equal(result,'ok');
  assert.equal(split(pairs).length,Number(count));
  const trace=[];
  let completed='';
  stats.cases++;
  function finish(failed,rows=[]) {
    stats.events+=trace.length;
    if(failed){
      stats.thrown[failed]++;
      if(completed.includes('U'))stats.afterReturn[failed]++;
    }
    const read=failed===null||failed==='second';
    if(!read)stats.notReached++;
    return [trace.join(','),completed||'-',failed?'!'+failed:'ok',rows.join(',')||'-',read?'1':'0'];
  }
  for(const [i,pair] of split(pairs).entries()){
    const [name,key]=pair.split('=');
    const path=(base==='/'?'':base)+'/'+key;
    const state=profiles[i];
    stats.finds++;
    const found=[name,'/elsewhere/foreign',42,i%2===0?1:0].join(':');
    trace.push('F:'+name+':'+(state==='Q'?'!':state==='H'?found:'-'));
    if(state==='Q')return finish('lookup');
    if(state==='H'){
      completed+='H';stats.found++;
      continue;
    }
    stats.missing++;
    stats.modified++;
    trace.push('M:'+path+':'+(state==='M'?'!':times[state]));
    if(state==='M')return finish('modified');
    stats.upserts++;
    trace.push(['U',name,path,times[state],0,state==='U'?'!':'+'].join(':'));
    if(state==='U')return finish('upsert');
    completed+='U';
    stats.returned++;
  }
  stats.reads++;
  if(second==='T') {
    trace.push('R:!');
    return finish('second');
  }
  const rows=independent[second];
  trace.push('R:'+rows.length);
  if(!rows.length)stats.empty++;
  stats.loaded++;stats.rows+=rows.length;
  return finish(null,rows);
}
const cases=inputs();
const [header,...data]=fixture.trimEnd().split('\n');
assert.equal(header,'first\tprofiles\tsecond\ttrace\tcompleted\tresult\trows\treads');
assert.equal(first.length,1471);
assert.equal(new Set(cases.map(s=>s.split('\t')[0])).size,1431);
assert.equal(cases.length,3649);
assert.equal(data.length,cases.length);
for(const [i,code] of cases.entries()){
  const fields=code.split('\t');
  assert.deepEqual(data[i].split('\t'),[...fields,...replay(fields)],code);
}
assert.deepEqual(stats,{cases:3649,events:20136,finds:7021,found:596,missing:5861,modified:5861,
  upserts:5297,returned:4733,reads:1957,empty:132,loaded:1825,rows:5079,notReached:1692,
  thrown:{lookup:564,modified:564,upsert:564,second:132},
  afterReturn:{lookup:264,modified:264,upsert:264,second:128}});
console.log(JSON.stringify({recheckReceipts:stats,sourceKotlin:'2.4.21',fixtureKotlin:'2.3.20',fixtureJre:21,status:'ok'}));
