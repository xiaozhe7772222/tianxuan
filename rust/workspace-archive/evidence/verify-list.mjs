// Node 24. Independent replay of synthetic source-locked listProjects suffix vs observeProjects.
// Read only pinned public source and these checked-in fixtures.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-order.mjs');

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
manager(184,'private fun dropParentDirectories(entities: List<WorkspaceEntity>)');
manager(546,'private fun projectFromEntity(entity: WorkspaceEntity): WorkspaceProject?');
const fixture = local('list.tsv');
assert.equal(createHash('sha256').update(fixture).digest('hex'),
  '20a9d98b7f42c4f2aaa5e7e0b0544da0d4dfd27b4291483672810da4021061f2');
const observe = local('observe.tsv').trimEnd().split('\n').slice(1);
const reference = new Map(observe.map(record=>{
  const [code,events,calls,status,projects]=record.split('\t');
  return [code,{events,calls,status,projects}];
}));
const decode = hex=>hex==='-'?'':Buffer.from(hex,'hex').swap16().toString('utf16le');
const ordering = new Map(local('order.tsv').trimEnd().split('\n').slice(1)
  .filter(line=>line.startsWith('K\t')).map(line=>{
    const [,,name,,result]=line.split('\t');
    return [decode(name),decode(result)];
  }));
const names = {
  N:["Zulu","alpha","Alpha"," 四 ","demo","B"," A ","Ω","k","z99","sdcard","Y","q","X","last"],
  S:["A-Σ","A1Σ","A_Σ","A.Σ","A Σ","Σ","σ","ς","ΟΣ","ος","οσ","Ος","ΟΣΑ","ΟσΑ","𐐀Σ"],
  W:["","𐐀","𐐨","ｋ","Ｋ","K","K","k","Å","Å","å","10","2","ß","SS"],
};
const ordinary = ['zulu','alpha','alpha',' 四 ','demo','b',' a ','ω','k','z99','sdcard','y','q','x','last'];
function comparisonKey(profile,id) {
  if (profile==='N') return ordinary[id];
  const name = names[profile][id];
  assert.ok(ordering.has(name),'name missing from order.tsv: '+name);
  return ordering.get(name);
}
function scenarios(observedRows) {
  const inputs=observedRows.map(line=>['N',line.split('\t')[0]]);
  const conversions='gafrentdlkxmzhi';
  const filters='0AQBPCUFKJRGIHA';
  for(const profile of ['S','W']) {
    for(let shift=0;shift<15;shift++) {
      const inner=[...conversions.slice(shift),...conversions.slice(0,shift)];
      inputs.push([profile,inner.map(c=>'A'+c).join('')]);
      inputs.push([profile,inner.map((c,i)=>filters[i]+c).join('')]);
    }
    inputs.push([profile,[...conversions].map((_,i)=>'A'+'gafr'[i%4]).join('')]);
    inputs.push([profile,'AgAfArAaAgAfArAaAgAfArAaAgAf!r']);
    inputs.push([profile,'-'],[profile,'Ag']);
  }
  return inputs;
}
const keys = {A:'/v/i/demo',Q:'/v/i/demo',B:'/v/i/demo/sub',P:'/v/i/demo2',
  C:'/v/s/team/folder',G:'/',I:'/v/i',H:'/v/i/demo/sub/grandchild'};
const drift = {U:'--',F:'B-',K:'-B',J:'BA',R:'AB'};
const key = (id,pass)=>keys[drift[id]?.[pass]??id];
const raw = id=>id==='Q'?'/fixture/raw-alias':keys[id]??'/fixture/'+id;

const joined = (arr,sep=',')=>arr.join(sep)||'-';
const stats = {batches:0,inputs:0,aborted:0,abortedRows:0,events:0,converted:0,stages:0,
  visible:0,hidden:0,suppressed:0,filtered:0,empty:0,visitDiff:0,visibleDiff:0,
  sameOutputDifferentVisits:0,firstThrowDiff:0};
function replay(profile,code) {
  const rows = code==='-'?[]:code.match(/../g);
  const gates=[], live=[], known=new Set(), retained=[];
  stats.batches++;
  stats.inputs+=rows.length;
  for (const [i,[id]] of rows.entries()) {
    gates.push('D'+i);
    if (id==='!') {
      stats.aborted++;
      stats.abortedRows+=rows.length;
      stats.events+=gates.length;
      if (profile==='N') assert.deepEqual(reference.get(code),
        {events:joined(gates),status:'!'+i,calls:'-',projects:'-'});
      return [joined(gates),'!'+i,'-','-','-','-'];
    }
    if (id!=='0') live.push(i);
  }
  for (const i of live) {
    gates.push('C'+i);
    const seen=key(rows[i][0],0);
    if (seen!=null) known.add(seen);
  }
  for (const i of live) {
    gates.push('F'+i);
    const current=key(rows[i][0],1);
    if (current==null || ![...known].some(other=>other!==current && other.startsWith(current+'/'))) {
      retained.push(i);
    }
  }
  stats.events+=gates.length;
  stats.filtered+=rows.length-retained.length;
  // Reuse the original single-row observation for each inner profile.
  // The matrix varies ordinal, name, stored path and ownership separately.
  const visits=retained.map(i=>{
    const [outer,inner]=rows[i];
    const one=reference.get('A'+inner);
    assert.ok(one.calls.startsWith('0:'));
    const signature=one.calls.slice(2);
    const outcome=signature.split('=')[1];
    stats.converted++;
    stats.stages+=signature.indexOf('=');
    let view=null;
    if (outcome==='ok') {
      const [,,,guest,bytes,,kind,hex]=one.projects.split(':');
      view=[i,names[profile][i],raw(outer),guest,bytes,Number(i%2===0),kind,hex].join(':');
      stats.visible++;
    } else if (outcome==='null') stats.hidden++;
    else stats.suppressed++;
    return {i,signature,view,key:comparisonKey(profile,i)};
  });
  const ordered=[...visits].sort((a,b)=>a.key===b.key?0:a.key<b.key?-1:1);
  const calls=xs=>joined(xs.map(v=>v.i+':'+v.signature));
  const firstThrow=xs=>xs.find(v=>v.signature.includes('=!'))?.i;
  const shown=xs=>xs.filter(v=>v.view!==null);
  const ids=xs=>joined(shown(xs).map(v=>v.i));
  const fields=xs=>joined(shown(xs).map(v=>v.view),'|');
  if (profile==='N') {
    assert.deepEqual(reference.get(code),{
      events:joined(gates),status:'ok',calls:calls(visits),projects:fields(visits),
    });
  }
  if (!shown(visits).length) stats.empty++;
  if (calls(visits)!==calls(ordered)) {
    stats.visitDiff++;
    if (ids(visits)===ids(ordered)) stats.sameOutputDifferentVisits++;
  }
  if (ids(visits)!==ids(ordered)) stats.visibleDiff++;
  if (firstThrow(visits)!==firstThrow(ordered)) stats.firstThrowDiff++;
  return [joined(gates),'ok',calls(visits),calls(ordered),ids(visits),fields(ordered)];
}
const [header,...lines]=fixture.trimEnd().split('\n');
assert.equal(header,'profile\trows\tprojection\tresult\tobserveCalls\tlistCalls\tobserveShown\tlistProjects');
const cases=scenarios(observe);
assert.equal(cases.length,1776);
assert.equal(new Set(cases.map(row=>row.join('\t'))).size,cases.length);
assert.equal(lines.length,cases.length);
for (const [i,[profile,code]] of cases.entries()) {
  assert.deepEqual(lines[i].split('\t'),[profile,code,...replay(profile,code)],'batch '+i);
}
assert.deepEqual(stats,{batches:1776,inputs:4477,aborted:149,abortedRows:399,events:12206,
  converted:3091,stages:12624,visible:979,hidden:716,suppressed:1396,filtered:987,empty:983,
  visitDiff:908,visibleDiff:206,sameOutputDifferentVisits:702,firstThrowDiff:279});
console.log(JSON.stringify({observeVsList:stats,sourceKotlin:'2.4.21',fixtureKotlin:'2.3.20',fixtureJre:21,status:'ok'}));
