// Node 24. No API calls, no credentials; only hash-locked public source and synthetic data.
import { strict as assert } from 'node:assert';
import { readFileSync, writeFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
import { createHash } from 'node:crypto';

const local = file => new URL(file, import.meta.url);
const contract = JSON.parse(readFileSync(local('format.json')));
const [root, mode, ...extra] = process.argv.slice(2);
if (!root || (mode && mode !== '--write') || extra.length) throw Error('Usage: node verify.mjs /path/to/v0.46.0 [--write]');
const base = realpathSync(root);
assert.equal(contract.source.commit,'4fd6a503b33ec1888824957bfdbbd71735716024');
const pinned = contract.source.gitBlobs;
assert.equal(Object.keys(pinned).length,14);
const source = {};
for (const [name, gitSha] of Object.entries(pinned)) {
  const path = realpathSync(resolve(base,name));
  assert.ok(path.startsWith(base + sep));
  const data = readFileSync(path);
  const actual = createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex');
  assert.equal(actual,gitSha,name);
  source[name.split('/').at(-1)] = data.toString('utf8');
}
const database = JSON.parse(source['57.json']).database;
assert.equal(database.version,contract.location.roomVersion);
assert.equal(contract.location.table,'kb_chunks');
assert.equal(contract.location.column,'embedding');
const entity = database.entities.find(e => e.tableName === contract.location.table);
const columns = entity.fields.map(f => ({name:f.columnName,affinity:f.affinity,nullable:!f.notNull}));
assert.deepEqual(columns,contract.roomColumns.map(({name,affinity,nullable}) => ({name,affinity,nullable})));
const declarations = source['KnowledgeEntities.kt'].split('data class KbChunkEntity(')[1].split('\n)')[0];
const fields = Array.from(declarations.matchAll(/val (\w+): (\w+\??)/g),m => [m[1],m[2]]);
assert.deepEqual(fields,contract.roomColumns.map(f => [f.name,f.kotlin]));
const {primaryKey, foreignKey, index} = contract.constraints;
assert.deepEqual(entity.primaryKey,{autoGenerate:false,columnNames:primaryKey});
assert.deepEqual(entity.foreignKeys,[foreignKey]);
assert.deepEqual(entity.indices.map(({name,unique,columnNames}) => ({name,unique,columnNames})),[index]);
assert.ok(entity.createSql.includes('`tokenCount` INTEGER NOT NULL,'));
assert.ok(source['KnowledgeMigrations.kt'].includes('Migration(53, 54)'));
assert.ok(source['KnowledgeMigrations.kt'].includes('`tokenCount` INTEGER NOT NULL DEFAULT 0,'));
assert.ok(declarations.includes('val embedding: ByteArray? = null'));
assert.ok(declarations.includes('val tokenCount: Int = 0'));
assert.deepEqual(entity.fields.map(f => f.columnName),Object.keys(contract.roomMapping));
const column = entity.fields.find(f => f.columnName === 'embedding');
assert.equal(column.affinity,'BLOB');
assert.ok(!column.notNull);
const kt = source['EmbeddingCache.kt'];
assert.ok(kt.includes('MAGIC = ' + contract.layout[0].value));
assert.ok(kt.includes('VERSION = ' + contract.layout[1].value));
assert.ok(kt.includes('HEADER = 4 + 4 + 4 + 32'));
assert.ok(kt.includes('sha256(chunk.docId, chunk.id, chunk.chunkIndex.toString(), chunk.text)'));
assert.ok(kt.includes('profileId.orEmpty(), provider, endpoint.toString(), model,'));
assert.ok(kt.includes('ByteBuffer.allocate(4).putInt(bytes.size).array()'));
assert.ok(kt.includes('digest.update(identity)'));
assert.ok(kt.includes('digest.digest(body)'));
assert.deepEqual(contract.layout.map(x => x.offset),[0,4,8,12,44]);
assert.deepEqual(contract.identity.map(x => x[0]),['domain','scope','profileId','provider','endpoint','model']);
assert.deepEqual(contract.binding.map(x => x[0]),['docId','id','chunkIndex','text','identity','payload']);
const hex = s => Buffer.from(s,'utf8').toString('hex');
const frame = s => {
  const data = Buffer.from(s,'utf8');
  const len = Buffer.alloc(4); len.writeInt32BE(data.length);
  return Buffer.concat([len,data]);
};
function words(values) {
  const output = Buffer.alloc(values.length * 4);
  values.forEach((w,i) => output.writeUInt32LE(w,i*4));
  return output;
}
const hash = data => createHash('sha256').update(Buffer.concat(data)).digest();
const baseCase = {
  provider:'fixture-provider', profile:'fixture-profile', endpoint:'https://unit.invalid/v1/embeddings',
  model:'fixture-model', doc:'d', id:'c', index:1, text:'晨钟与日出。', bits:[0x3f800000,0],
};
// Change each bound field in isolation, preserving exact binary32 patterns.
const fixtures = [
  ['reference',{}],['global',{profile:null}],['empty-profile',{profile:''}],['provider',{provider:'模拟🛰️'}],
  ['profile',{profile:'other'}],['endpoint',{endpoint:'https://unit.invalid/other/embeddings'}],
  ['model',{model:'FIXTURE-MODEL'}],['document',{doc:'文档'}],['chunk',{id:'片🌠'}],['index',{index:-2147483648}],
  ['text',{text:'日出与晨钟。'}],['payload',{bits:[0,0x3f800000]}],
  ['global-complex',{profile:null,index:2147483647,endpoint:'http://127.0.0.1:8891/embedding',
    text:'  组合e\u0301\u0000🌌\r\n\t末尾 ',bits:[0x80000000,0x00000001,0xff7fffff,0x3eaaaaab,0x7f7fffff]}],
  ['separator-a',{profile:'a',provider:'b:c'}],['separator-b',{profile:'a:b',provider:'c'}],
  ['empty',{bits:[]}],['all-zero',{bits:[0x00000000,0x80000000]}],['nan',{bits:[0x3f800000,0x7fc01234]}],
  ['positive-infinity',{bits:[0x7f800000]}],['negative-infinity',{bits:[0xff800000]}],
];
const output = ['case\tvalid\tproviderHex\tprofileHexOrDash\tendpointHex\tmodelHex\tdocHex\tidHex\tindex\ttextHex\tpayloadLEHex\tblobHex'];
const labels = new Set();
for (const [name,patch] of fixtures) {
  const {provider,profile,endpoint,model,doc,id,index,text,bits} = {...baseCase,...patch};
  const identity = hash(['knowledge-vector-v1',profile===null?'global':'profile',profile??'',provider,endpoint,model].map(frame));
  const body = words(bits);
  const binding = hash([...([doc,id,index.toString(),text].map(frame)),identity,body]);
  const blob = Buffer.concat([words([0x7fc05458,1,bits.length]),binding,body]);
  const vector = bits.map((_,i) => body.readFloatLE(i*4));
  const valid = vector.every(Number.isFinite) && vector.some(v => v !== 0);
  assert.ok(!labels.has(binding.toString('hex')));
  labels.add(binding.toString('hex'));
  output.push([name,valid?'hit':'miss',hex(provider),profile === null ? '-' : hex(profile),
    hex(endpoint),hex(model),hex(doc),hex(id),String(index),hex(text),body.toString('hex'),blob.toString('hex')].join('\t'));
}
const file = local('fixtures.tsv');
const expected = output.join('\n') + '\n';
if (mode === '--write') writeFileSync(file,expected);
else assert.equal(readFileSync(file,'utf8').replaceAll('\r\n','\n'),expected);
console.log(JSON.stringify({sourceBlobs:Object.keys(pinned).length,fields:entity.fields.length,
  vectors:fixtures.length,fixtureSha256:createHash('sha256').update(expected).digest('hex'),status:'ok'}));
