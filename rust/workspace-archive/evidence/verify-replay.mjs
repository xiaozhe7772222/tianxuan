// Node 24. Independent replay of synthetic source-locked listProjects first read through display.
// Read only pinned public source and these checked-in fixtures.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-receipts.mjs');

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

function locked(file,sha) {
  const text=local(file);
  assert.equal(createHash('sha256').update(text).digest('hex'),sha,file);
  return text;
}
const firstText=locked('first-read.tsv','ae869e877b7ddfaa7cf4b12b8d9ec28b83ac4325409c560cdcae5afdafb1dbbd');
const receiptText=locked('receipts.tsv','bdf312f5fb80305c59db80b97ba22416d200430381fe39c0b2567a15c55f689c');
const observed=locked('observe.tsv','411c9f0c7c5a014f7f00fa8cdb7d3c133a29e12b6a0f7894320132f4eddd6313');
const fixture=locked('replay.tsv','7f4fd3e1a1c7cc4e813fab27515dff5af83d3ea88ff44a33e78f2afa303fbe6b');
const lines=raw=>raw.trimEnd().split('\n').slice(1).map(s=>s.split('\t'));
const first=lines(firstText), receipts=lines(receiptText);
function matrix(){
  const outer='0AQBPCUFKJRGIH!', inner='gafrentdlkxmzhi';
  const set = new Set(['AgAfAr','AgBgHg','AfQaUg','0a0g0r','AnAtAe','AkAlAz']);
  for(let i=0;i<15;i++){
    set.add('A'+inner[i]+'A'+inner[(i+1)%15]+'A'+inner[(i+2)%15]);
    for(let j=0;j<15;j++){
      set.add(outer[i]+inner[j]+outer[(i+3)%15]+inner[(j+7)%15]+outer[(i+8)%15]+inner[(j+12)%15]);
    }
  }
  return [...set];
}
function inputs(){
  const cases=new Set(), profiles=matrix();
  const add=(f,r,p)=>cases.add([f,r,p].join('\t'));
  first.forEach((row,i)=>{if(row[8]!=='ok')add(i+1,0,'_');});
  let sequence=0;
  receipts.forEach((row,i)=>{
    add(row[0],i+1,row[5]!=='ok'?'_':row[6]==='-'?'-':profiles[sequence++%profiles.length]);
  });
  for(const i of [77,3052]){
    const r=receipts[i-1];
    if(r[0]!=='77'||r[1]!=='SSS'||r[2]!== (i===77?'A':'B'))throw Error('receipt order');
    for(const p of profiles)add(r[0],i,p);
  }
  return [...cases];
}
const keys = {A:'/v/i/demo',Q:'/v/i/demo',B:'/v/i/demo/sub',P:'/v/i/demo2',
  C:'/v/s/team/folder',G:'/',I:'/v/i',H:'/v/i/demo/sub/grandchild'};
const drift = {U:'--',F:'B-',K:'-B',J:'BA',R:'AB'};
const key = (id,pass)=>keys[drift[id]?.[pass]??id];

const single=new Map(lines(observed).map(([code,,call,,view])=>[code,{call,view}]));
const stats={cases:0,firstFailed:0,candidateFailed:0,secondThrew:0,emptyRead:0,nonemptyRead:0,
  outerThrew:0,ok:0,emptyDisplay:0,nonemptyDisplay:0,visits:0,returnedUpserts:0,
  projectionEvents:0,filtered:0,conversions:0,visible:0,hidden:0,suppressed:0,
  afterUpsert:{candidate:0,second:0,outer:0}};
const joined=(arr,delim=',')=>arr.join(delim)||'-';
function replay([fid,rid,profile]){
  stats.cases++;
  const f=first[Number(fid)-1], r=receipts[Number(rid)-1];
  if(f[8]!=='ok'){
    assert.equal(rid,'0');assert.equal(profile,'_');
    stats.firstFailed++;
    return ['-',f[8],'-','-','-'];
  }
  assert.equal(r[0],fid);
  const visits=(r[4]==='-'?'':r[4])+({'!lookup':'Q','!modified':'M','!upsert':'X'}[r[5]]??'');
  const upserts=visits.split('U').length-1;
  stats.returnedUpserts+=upserts;stats.visits+=visits.length;
  const fields=[visits||'-'];
  if(r[5]!=='ok'){
    assert.equal(profile,'_');
    if(r[5]==='!second'){
      stats.secondThrew++;if(upserts)stats.afterUpsert.second++;
    }else{
      stats.candidateFailed++;if(upserts)stats.afterUpsert.candidate++;
    }
    return [...fields,r[5],'-','-','-'];
  }
  assert.equal(r[7],'1');
  const read=r[6]==='-'?[]:r[6].split(',').map(row=>row.split(':'));
  const observations=profile==='-'?[]:profile.match(/../g);
  assert.equal(read.length,observations.length);
  if(read.length)stats.nonemptyRead++;else stats.emptyRead++;
  const trace=[],live=[],known=[],retained=[];
  for (const [i,[outer]] of observations.entries()) {
    trace.push('D'+i);
    if(outer==='!'){
      stats.outerThrew++;if(upserts)stats.afterUpsert.outer++;
      stats.projectionEvents+=trace.length;
      return [...fields,'!outer'+i,joined(trace),'-','-'];
    }
    if(outer!=='0')live.push(i);
  }
  for(const i of live){
    trace.push('C'+i);
    const k=key(observations[i][0],0);
    if(k!==undefined)known.push(k);
  }
  for(const i of live){
    trace.push('F'+i);
    const k=key(observations[i][0],1);
    if(k===undefined||!known.some(other=>other!==k&&other.startsWith(k+'/')))retained.push(i);
  }
  stats.projectionEvents+=trace.length;stats.filtered+=read.length-retained.length;
  // All three names here have explicit, locale-independent lowercase keys.
  // A and B differ only in the ordering of the two tied second-read rows.
  const rank=i=>({'旧':1,Alias:0,alias:0})[read[i][0]];
  assert.ok(retained.every(i=>rank(i)!==undefined));
  retained.sort((a,b)=>rank(a)-rank(b));
  const calls=[],views=[];
  for(const i of retained){
    const [name,path,,owns]=read[i];
    const {call,view}=single.get('A'+observations[i][1]);
    assert.ok(call.startsWith('0:'));
    calls.push(i+call.slice(1));
    stats.conversions++;
    if(call.endsWith('=ok')){
      const [,,,guest,bytes,,type,hex]=view.split(':');
      views.push([i,name,path,guest,bytes,owns,type,hex].join(':'));
      stats.visible++;
    }else if(call.endsWith('=null'))stats.hidden++;
    else stats.suppressed++;
  }
  stats.ok++;
  if(views.length)stats.nonemptyDisplay++;else stats.emptyDisplay++;
  return [...fields,'ok',joined(trace),joined(calls),joined(views,'|')];
}
const [header,...data]=fixture.trimEnd().split('\n');
assert.equal(header,'first\treceipt\tprofile\tvisits\tstatus\tprojection\tconversions\tshown');
const cases=inputs();
assert.equal(new Set(cases.map(code=>code.split('\t')[0])).size,1471);
assert.equal(new Set(cases.map(code=>code.split('\t')[1])).size,3650); // including 0
assert.equal(matrix().length,246);
assert.equal(cases.length,4179);
assert.equal(data.length,cases.length);
for(const [i,code] of cases.entries()){
  const fields=code.split('\t');
  assert.deepEqual(data[i].split('\t'),[...fields,...replay(fields)],code);
}
assert.deepEqual(stats,{cases:4179,firstFailed:40,candidateFailed:1692,secondThrew:132,
  emptyRead:132,nonemptyRead:2183,outerThrew:390,ok:1925,emptyDisplay:1076,nonemptyDisplay:849,
  visits:8491,returnedUpserts:6203,projectionEvents:16070,filtered:1785,conversions:3594,
  visible:991,hidden:722,suppressed:1881,afterUpsert:{candidate:792,second:128,outer:334}});
// Keep the proposed scalar-only sample seam tied to actual oracle cases.
// This is not an FFI export or an execution of a preview application.
for(const [rid,profile,visits,status,visible] of [
  [77,'AgAfAr','UUU','ok',3],[1944,'-','UUU','ok',0],
  [3607,'_','UUU','!second',0],[2494,'_','UUX','!upsert',0],
]){
  const match=data.filter(s=>s.startsWith(['77',rid,profile,visits,status,''].join('\t')));
  assert.equal(match.length,1);
  const shown=match[0].split('\t')[7];
  assert.equal(shown==='-'?0:shown.split('|').length,visible);
}
console.log(JSON.stringify({listReplay:stats,sourceKotlin:'2.4.21',fixtureKotlin:'2.3.20',fixtureJre:21,status:'ok'}));
