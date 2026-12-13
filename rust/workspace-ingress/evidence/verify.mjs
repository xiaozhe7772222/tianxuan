// Node 24. Public upstream source only; never supply an application data directory.
// This new synthetic protocol is NOT a v0.46.0 on-disk or wire format.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync,realpathSync } from 'node:fs';
import { resolve,sep } from 'node:path';
const commit='4fd6a503b33ec1888824957bfdbbd71735716024';
assert.equal(process.argv.length,3,'argument: clean v0.46.0 upstream source');
const root=realpathSync(process.argv[2]);
const db='core/database/src/main/java/top/wkbin/tianxuan/core/database/';
const rt='runtime/src/main/java/top/wkbin/tianxuan/runtime/';
const sha=(algo,b)=>createHash(algo).update(b).digest('hex');
function publicSource(relative,blob) {
  const path=realpathSync(resolve(root,relative));
  assert.ok(path.startsWith(root+sep));
  const data=readFileSync(path);
  assert.equal(createHash('sha1').update('blob '+data.length+'\0').update(data).digest('hex'),blob,relative);
  return data.toString('utf8');
}
function lines(text,checks){
  const source=text.split('\n');
  for(const [line,part] of checks)assert.ok(source[line-1].includes(part),'source line '+line);
}
lines(publicSource(db+'AppDatabase.kt','e7250d9e99258b072ac5be04a59aaa50ab3a9e28'),[
  [14,'const val SCHEMA_VERSION: Int = 57'],[25,'WorkspaceEntity::class'],[58,'version = SCHEMA_VERSION'],
]);
lines(publicSource(db+'WorkspaceEntity.kt','4767fe96a6a1f4f50f027061cef482a6e6b1e8a7'),[
  [12,'@Entity(tableName = "workspaces")'],[14,'@PrimaryKey val name: String'],[15,'val path: String'],
  [16,'val createdAt: Long'],[18,'val ownsDirectory: Boolean = true'],
  [23,'SELECT * FROM workspaces ORDER BY createdAt ASC'],[24,'fun observeAll(): Flow<List<WorkspaceEntity>>'],
  [26,'SELECT * FROM workspaces ORDER BY createdAt ASC'],[27,'suspend fun listAll(): List<WorkspaceEntity>'],
]);
lines(publicSource(db+'PersistenceRepositories.kt','fdad250f3443d59d46b2cb8b7580da1f9f0bc5a1'),[
  [215,'class RoomWorkspaceRepository(private val dao: WorkspaceDao) : WorkspaceRepository'],
  [216,'override fun observeAll() = dao.observeAll()'],[217,'override suspend fun listAll() = dao.listAll()'],
]);
lines(publicSource(rt+'WorkspaceManager.kt','baf1abe5b45cf128c7129cf8973d58c9835b7173'),[
  [150,'workspaceDao.observeAll().map'],[154,'suspend fun listProjects()'],[156,'pathManager.workspaceDir.mkdirs()'],
  [157,'workspaceDao.listAll()'],[164,'workspaceDao.upsert(WorkspaceEntity(name, dir.path, dir.lastModified(), ownsDirectory = false))'],
  [167,'workspaceDao.listAll()'],
]);
const schema=JSON.parse(publicSource('core/database/schemas/top.wkbin.tianxuan.core.database.AppDatabase/57.json',
  '843630a285625d9e5725470279211763111024dc')).database;
assert.equal(schema.version,57);
assert.equal(schema.identityHash,'9a9e264c167571d95c7ff8deef0f6041');
const matches=schema.entities.filter(e=>e.tableName==='workspaces');
assert.equal(matches.length,1);
assert.deepEqual(matches[0].primaryKey,{autoGenerate:false,columnNames:['name']});
assert.deepEqual(matches[0].fields,['name','path','createdAt','ownsDirectory'].map((fieldPath,i)=>({
  fieldPath,columnName:fieldPath,affinity:i<2?'TEXT':'INTEGER',notNull:true,
})));

const owner=0x89abcdef, min=-(1n<<63n), max=(1n<<63n)-1n;
function packet(rows) {
  const out=Buffer.alloc(16+12*rows.length);
  out.write('TXWI',0,'ascii'); out[4]=1; out[5]=1;
  out.writeUInt16BE(57,6); out.writeUInt32BE(owner,8);
  out.writeUInt16BE(1,12); out.writeUInt16BE(rows.length,14);
  for(const [i,[slot,time,bit]] of rows.entries()){
    const p=16+12*i;
    out.writeUInt16BE(slot,p); out.writeBigInt64BE(time,p+2);out[p+10]=bit;
  }
  return out;
}
function classify(b) {
  if(b.length>3088)return 'TooLarge';
  if(b.length<16)return 'Header';
  if(!b.subarray(0,4).equals(Buffer.from('TXWI')))return 'Magic';
  if(b[4]!==1)return 'Version';
  if(b[5]!==1)return 'Source';
  if(b.readUInt16BE(6)!==57)return 'Schema';
  if(b.readUInt32BE(8)!==owner||b.readUInt16BE(12)!==1)return 'Context';
  const n=b.readUInt16BE(14);
  if(n>256)return 'Count';
  if(b.length!==16+n*12)return 'Length';
  const slots=new Set();
  let marked=0,ties=0,prev=null;
  for(let p=16;p<b.length;p+=12){
    const id=b.readUInt16BE(p);
    if(id===0||id>n)return 'Slot';
    if(slots.has(id))return 'Duplicate';
    slots.add(id);
    if(b[p+10]>1)return 'Ownership';
    if(b[p+11]!==0)return 'Reserved';
    const time=b.readBigInt64BE(p+2);
    if(prev!==null&&prev>time)return 'TimeOrder';
    if(prev===time)ties++;
    prev=time;
    marked+=b[p+10];
  }
  return [n,marked,ties].join(':');
}
function corpus(){
  const items=[];
  const add=(id,b)=>items.push([id,b.toString('hex')||'-',classify(b)]);
  const rows=[[3,min,1],[1,7n,0],[2,7n,1]], main=packet(rows);
  add('empty',packet([]));add('signed-tie',main);
  add('reverse-tie',packet([rows[0],rows[2],rows[1]]));
  add('extremes',packet([[4,min,0],[3,-1n,1],[1,0n,0],[2,max,1]]));
  add('backwards',packet([[1,max,1],[2,min,1]]));
  add('repeated',packet([[1,0n,1],[1,0n,0]]));
  add('max-count',packet(Array.from({length:256},(_,i)=>[256-i,min,i%2])));
  add('too-many',packet(Array.from({length:257},(_,i)=>[i+1,max,0])));
  for(let end=0;end<main.length;end++)add('cut-'+end,main.subarray(0,end));
  for(const extra of [1,11,12,13,3036,3037])add('append-'+extra,Buffer.concat([main,Buffer.alloc(extra)]));
  for(const [label,pos] of [['version',4],['source',5],['ownership',26],['reserved',27]]){
    for(let value=0;value<256;value++){
      const b=Buffer.from(main);b[pos]=value;add(label+'-'+value,b);
    }
  }
  for(let bit=0;bit<8*main.length;bit++){
    const b=Buffer.from(main);b[bit>>3]^=1<<(bit&7);add('bit-'+bit,b);
  }
  for(const [label,pos] of [['schema',6],['round',12],['count',14],['slot',16]]){
    for(const value of [0,1,2,3,4,27,56,57,58,255,256,257,32768,65535]){
      const b=Buffer.from(main);b.writeUInt16BE(value,pos);add(label+'-'+value,b);
    }
  }
  return items;
}
const cases=corpus();
const expected='id\thex\tresult\n'+cases.map(row=>row.join('\t')).join('\n')+'\n';
const tally={};
for(const [,,result] of cases){
  const key=result.includes(':')?'Summary':result;
  tally[key]=(tally[key]??0)+1;
}
const stored=readFileSync(new URL('frames.tsv',import.meta.url),'utf8').replaceAll('\r\n','\n');
assert.equal(sha('sha256',stored),'bf45b2e4cc9c5c7eccdc8e0323e1bc5320d93570bce0713ddb06c812001fb28e');
assert.equal(stored,expected);
assert.equal(new Set(cases.map(row=>row[0])).size,1562);
assert.deepEqual(tally,{Summary:145,TimeOrder:65,Duplicate:7,TooLarge:2,Header:16,Length:59,
  Version:263,Source:263,Ownership:275,Reserved:279,Magic:32,Schema:29,Context:61,Count:11,Slot:55});
console.log(JSON.stringify({commit,scope:'synthetic TXWI v1 only',schemaShape:57,gitBlobs:5,cases:cases.length,tally,status:'ok'}));
