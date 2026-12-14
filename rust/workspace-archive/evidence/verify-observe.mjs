// Node 24. Independent replay of synthetic source-locked observeProjects batches.
// Read only pinned public source and these checked-in fixtures.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-project.mjs');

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
manager(150,'fun observeProjects(): Flow<List<WorkspaceProject>> = workspaceDao.observeAll().map { entities ->');
manager(151,'dropParentDirectories(entities).mapNotNull { runCatching { projectFromEntity(it) }.getOrNull() }');
manager(152,'}.flowOn(Dispatchers.IO)');
manager(154,'suspend fun listProjects()');
manager(159,'WorkspaceProjectIndex.discover(');
manager(164,'workspaceDao.upsert(');
manager(170,'.sortedBy { it.name.lowercase() }');
manager(184,'private fun dropParentDirectories(entities: List<WorkspaceEntity>): List<WorkspaceEntity>');
manager(185,'val live = entities.filter { File(it.path).isDirectory }');
manager(187,'.mapNotNull { runCatching { File(it.path).canonicalPath }.getOrNull() }');
manager(188,'.toSet()');
manager(190,'val entityCanonical = runCatching { File(entity.path).canonicalPath }.getOrNull()');
manager(191,'?: return@filter true');
manager(193,'otherPath != entityCanonical && otherPath.startsWith(entityCanonical + File.separator)');
const entity = pinned('WorkspaceEntity.kt','4767fe96a6a1f4f50f027061cef482a6e6b1e8a7');
entity(14,'@PrimaryKey val name: String');
entity(15,'val path: String');
entity(23,'SELECT * FROM workspaces ORDER BY createdAt ASC');
entity(24,'fun observeAll(): Flow<List<WorkspaceEntity>>');
const repository = pinned('PersistenceRepositories.kt','fdad250f3443d59d46b2cb8b7580da1f9f0bc5a1');
repository(36,'fun observeAll(): Flow<List<WorkspaceEntity>>');
repository(215,'class RoomWorkspaceRepository(private val dao: WorkspaceDao)');
repository(216,'override fun observeAll() = dao.observeAll()');
const vm = pinned('WorkspaceViewModel.kt','7fb56df6f3e8a4cafd38351258e00b75139e0862');
vm(226,'val projects: StateFlow<List<WorkspaceProject>> = workspaceManager.observeProjects()');
vm(227,'.onEach { if (_loadingProjects.value) _loadingProjects.value = false }');
vm(228,'.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())');
vm(230,'val projectNames = projects.map { it.map(WorkspaceProject::name) }');

const fixture = local('observe.tsv');
assert.equal(createHash('sha256').update(fixture).digest('hex'),
  '411c9f0c7c5a014f7f00fa8cdb7d3c133a29e12b6a0f7894320132f4eddd6313');
function scenarios() {
  const filters='0!AQBPCUFKJRGIH';
  const conversions='gafrentdlkxmzhi';
  const inputs=new Set(['-']);
  for (const f of filters) for (const p of conversions) inputs.add(f+p);
  for (const a of filters) for (const b of filters) for (const [x,y] of ['ag','et','zl'])
    inputs.add(a+x+b+y);
  for (const a of conversions) for (const b of conversions) for (const [x,y] of ['AQ','AB','UF'])
    inputs.add(x+a+y+b);
  for (const p of conversions) for (const [x,y] of [
    ['Ag','BrCg'],['Qa','HfBr'],['Bg','AeAa'],['!g','Cg!f'],['Ue','FzCg'],
    ['Cr','Pa!a'],['0z','0rAg'],['Ag','!gQr'],['Ia','QzCr']
  ]) inputs.add(x+'B'+p+y);
  inputs.add([...conversions].map(p=>'A'+p).join(''));
  inputs.add([...conversions].reverse().map(p=>'Q'+p).join(''));
  inputs.add([...filters.replace('!','A')].map(f=>f+'g').join(''));
  inputs.add([...filters.replace('!','A')].reverse().map(f=>f+'a').join(''));
  inputs.add('AgAaAfAr');
  inputs.add('QgAgQfAa');
  return [...inputs];
}
const names = ['Zulu','alpha','Alpha',' 四 ','demo','B',' A ','Ω','k','z99','sdcard','Y','q','X','last'];
const keys = {A:'/v/i/demo',Q:'/v/i/demo',B:'/v/i/demo/sub',P:'/v/i/demo2',
  C:'/v/s/team/folder',G:'/',I:'/v/i',H:'/v/i/demo/sub/grandchild'};
const drift = {U:'--',F:'B-',K:'-B',J:'BA',R:'AB'};
const key = (id,pass)=>keys[drift[id]?.[pass]??id];
const raw = id=>id==='Q'?'/fixture/raw-alias':keys[id]??'/fixture/'+id;
const hex = s=>Buffer.from(s,'utf16le').swap16().toString('hex')||'-';
const shown = {
  g:['/workspace/demo',7+5,'GENERAL',hex('')],
  a:['/workspace/demo',7,'ANDROID',hex('K')],
  f:['/sdcard/team/folder',7+5,'FLUTTER',hex('')],
  r:['/workspace/packages/example',BigInt.asIntN(64,2n**63n),'REVERSE',hex('note\ud800')],
};
const hidden = {e:'D=null',n:'DL=null',t:'DL=null'};
const thrown = {
  d:'D=!directory',l:'DL=!names',k:'DLT=!type',x:'DLTPG=!outside',m:'DLTPG=!s',
  z:'DLTPGB=!size',h:'DLTPG=!d',i:'DLTPG=!i',
};
const stats = {batches:0,inputs:0,aborted:0,abortedRows:0,D:0,C:0,F:0,converted:0,stages:0,
  visible:0,hidden:0,suppressed:0,filtered:0,empty:0};
function replay(code) {
  const rows = code==='-'?[]:code.match(/../g);
  const projection = [], live = [], known = new Set(), retained = [];
  const conversions = [], projects = [];
  const log = (pass,index)=>{projection.push(pass+index); stats[pass]++;};
  stats.batches++;
  stats.inputs+=rows.length;
  for (const [i,[outer]] of rows.entries()) {
    log('D',i);
    if (outer==='!') {
      stats.aborted++;
      stats.abortedRows+=rows.length;
      return [projection.join(','),'-','!'+i,'-'];
    }
    if (outer!=='0') live.push(i);
  }
  for (const i of live) {
    log('C',i);
    const collected = key(rows[i][0],0);
    if (collected!=null) known.add(collected);
  }
  for (const i of live) {
    log('F',i);
    const current = key(rows[i][0],1);
    if (current==null || ![...known].some(other=>other!==current && other.startsWith(current+'/'))) {
      retained.push(i);
    }
  }
  stats.filtered+=rows.length-retained.length;
  for (const i of retained) {
    const [outer,inner] = rows[i];
    const signature = hidden[inner]??thrown[inner]??'DLTPGB=ok';
    conversions.push(i+':'+signature);
    stats.converted++;
    stats.stages+=signature.indexOf('=');
    if (hidden[inner]) { stats.hidden++; continue; }
    if (thrown[inner]) { stats.suppressed++; continue; }
    const [guest,size,kind,label] = shown[inner];
    stats.visible++;
    projects.push([i,names[i],raw(outer),guest,size,Number(i%2===0),kind,label].join(':'));
  }
  if (!projects.length) stats.empty++;
  return [projection.join(',')||'-',conversions.join(',')||'-','ok',projects.join('|')||'-'];
}
const required = new Set(scenarios());
assert.equal(required.size,1708);
const [header,...records] = fixture.trimEnd().split('\n');
assert.equal(header,'rows\tprojection\tconversions\tresult\tprojects');
for (const record of records) {
  const [code,...actual] = record.split('\t');
  assert.ok(required.delete(code),record);
  assert.deepEqual(actual,replay(code),record);
}
assert.equal(required.size,0);
assert.deepEqual(stats,{batches:1708,inputs:3515,aborted:147,abortedRows:369,
  D:3410,C:3015,F:3015,converted:2429,stages:9870,visible:779,hidden:590,
  suppressed:1060,filtered:717,empty:977});
console.log(JSON.stringify({observeProjects:stats,sourceKotlin:'2.4.21',fixtureKotlin:'2.3.20',status:'ok'}));
