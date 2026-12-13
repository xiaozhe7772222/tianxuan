// Node 24. Independent replay of synthetic source-locked single-row projectFromEntity decisions.
// Read only pinned public source and these checked-in fixtures.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-size.mjs');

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
manager(101,'data class WorkspaceProject(');
for (const [offset,name] of ['name','path','linuxPath','sizeBytes','ownsDirectory','projectType','packageName'].entries()) {
  manager(102+offset,'val '+name+':');
}
manager(546,'private fun projectFromEntity(entity: WorkspaceEntity): WorkspaceProject?');
manager(548,'if (!directory.isDirectory || WorkspaceArchive.hasPendingImport(directory)) return null');
manager(549,'val type = detectProjectType(directory)');
manager(550,'val pkg = extractPackageName(directory, type)');
for (const [offset,assignment] of [
  'name = entity.name','path = entity.path','linuxPath = linuxPathFor(directory)',
  'sizeBytes = sizeOf(directory)','ownsDirectory = entity.ownsDirectory',
  'projectType = type','packageName = pkg',
].entries()) manager(552+offset,assignment+',');
const entity = pinned('WorkspaceEntity.kt','4767fe96a6a1f4f50f027061cef482a6e6b1e8a7');
entity(14,'@PrimaryKey val name: String');
entity(15,'val path: String');
entity(16,'val createdAt: Long');
entity(18,'val ownsDirectory: Boolean = true');
const archive = pinned('WorkspaceArchive.kt','af8de94e4c57946626b9066791b9b7bdd446d22e');
archive(29,'LEGACY_STAGE = ".tianxuan-import-staging"');
archive(30,'STAGE_PREFIX = ".tianxuan-import-staging-"');
archive(35,'name == LEGACY_STAGE || name.startsWith(STAGE_PREFIX)');
archive(37,'directory.list()?.any(::staging) != false');

const fixture = local('project.tsv');
assert.equal(createHash('sha256').update(fixture).digest('hex'),
  '4aabed1a35e9983dcd248552d1d95ade35c02e985accd11aed8b66d07fcb5d07');
const entities = {
  A:['linked-project','/fixture/stored','0'],
  B:['demo','/v/i/demo','1'],
  C:['sdcard','/v/s/team/folder','0'],
  D:[' raw 名 ','/v/i/odd','1'],
};
const guests = {
  I:'/workspace/demo',N:'/workspace/packages/example',S:'/sdcard/team/folder',
  R:'/sdcard',P:'/workspace',
};
const metadata = {G:'GENERAL',A:'ANDROID',F:'FLUTTER',R:'REVERSE'};
const inferred = {g:'GENERAL',a:'ANDROID',f:'FLUTTER',r:'REVERSE',d:'REVERSE'};
const max=9223372036854775807n;
const observed = {F:12n,P:7n,W:max+1n,Z:max+max+2n,L:0n,C:0n,R:13n,B:max+1n};
const stage = '.tianxuan-import-staging';
const unlink = '.tianxuan-unlinked-project';
const names = {
  N:null,L:[stage],P:[stage+'-'],T:['ordinary',stage+'-tx'],U:[unlink],
  M:['.tianxuan-project.properties'],C:[],F:[stage+'2',stage.toUpperCase()],
  S:['ordinary',unlink,stage+'-old'],
};
function label(type,text) {
  if (type==='GENERAL' || 'MN!'.includes(text)) return '-';
  const value = {
    ANDROID:text==='G'?'G':text==='C'?'not trusted':'K',
    FLUTTER:text==='C'?'two':'Y',
    REVERSE:text==='C'?'note\ud800':'I',
  }[type];
  return Buffer.from(value,'utf16le').swap16().toString('hex');
}
function replay([row,gate,kind,text,path,bytes]) {
  const stop = (trace,result)=>[trace,result,...Array(7).fill('-')];
  if (gate==='0') return stop('D','null');
  if (gate==='!') return stop('D','!directory');
  if (gate==='E') return stop('DL','!names');
  if (names[gate]?.some(n=>n===stage || n.startsWith(stage+'-'))!==false) return stop('DL','null');
  if (kind==='!') return stop('DLT','!type');
  const type = metadata[kind]??inferred[kind];
  const hex = label(type,text);
  if (path==='x') return stop('DLTPG','!outside');
  if ('dis'.includes(path)) return stop('DLTPG','!'+path);
  if ('DT'.includes(bytes)) return stop('DLTPGB','!size');
  const [name,stored,owned]=entities[row];
  return ['DLTPGB','ok',name,stored,guests[path],BigInt.asIntN(64,observed[bytes]).toString(),owned,type,hex];
}
const required = new Set();
const add = (...cells)=>required.add(cells.join('\t'));
for (const gate of '0!NELPTUMCFS') for (const profile of ['!!dD','GYdD','F!ST','aGNP','RCIW'])
  add('D',gate,...profile);
for (const row of 'AB') for (const type of 'GAFRgafrd!') for (const text of 'YMN!GC')
  add(row,'M',type,text,row==='A'?'N':'I','F');
for (const kind of '!Ar') for (const path of 'INSRPxdis') for (const bytes of 'FPWZLTCRBD')
  add('C','C',kind,'Y',path,bytes);
for (const row of 'ABCD') for (const kind of 'GAFR') for (const path of 'INSRP') for (const bytes of 'FPWZLB')
  add(row,'U',kind,'Y',path,bytes);
assert.equal(required.size,930);
const stats={cases:0,stages:0,shown:0,hidden:0,failed:0,nonempty:0,wrapped:0,partial:0,
  GENERAL:0,ANDROID:0,REVERSE:0,FLUTTER:0};
const [header,...rows]=fixture.trimEnd().split('\n');
assert.equal(header,'row\tgate\ttypeCase\tlabelCase\tguestCase\tsizeCase\ttrace\tresult\tname\tpath\tlinuxPath\tsizeBytes\townsDirectory\tprojectType\tpackageHex');
for (const line of rows) {
  const cells = line.split('\t');
  assert.equal(cells.length,15);
  const inputs=cells.slice(0,6);
  assert.ok(required.delete(inputs.join('\t')),line);
  assert.deepEqual(cells.slice(6),replay(inputs),line);
  stats.cases++;
  stats.stages+=cells[6].length;
  if (cells[7]==='ok') {
    stats.shown++;
    stats[cells[13]]++;
    if (cells[14]!=='-') stats.nonempty++;
    if (observed[inputs[5]]>max) stats.wrapped++;
    if ('PB'.includes(inputs[5])) stats.partial++;
  } else if (cells[7]==='null') stats.hidden++;
  else stats.failed++;
}
assert.equal(required.size,0);
assert.deepEqual(stats,{cases:930,stages:5008,shown:676,hidden:30,failed:224,nonempty:490,
  wrapped:274,partial:184,GENERAL:144,ANDROID:188,REVERSE:200,FLUTTER:144});
console.log(JSON.stringify({projectFromEntity:stats,fields:7,sourceKotlin:'2.4.21',
  fixtureKotlin:'2.3.20',status:'ok'}));
