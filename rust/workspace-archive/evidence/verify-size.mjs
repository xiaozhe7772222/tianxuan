// Node 24. Independent replay of synthetic source-locked sizeOf decisions.
// Read only pinned public source and these checked-in fixtures.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-guest-display.mjs');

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
manager(555,'sizeBytes = sizeOf(directory)');
manager(931,'private fun sizeOf(file: File): Long = file.walkTopDown()');
manager(932,'.onEnter { directory -> !java.nio.file.Files.isSymbolicLink(directory.toPath()) }');
manager(933,'.filter { it.isFile && !java.nio.file.Files.isSymbolicLink(it.toPath()) }');
manager(934,'.sumOf { it.length() }');
const versions = pinned('libs.versions.toml','91c1b4592be8dad0352e2a8463aac8c899d25dd4');
versions(6,'kotlin = "2.4.21"');

const raw = local('size.tsv');
assert.equal(createHash('sha256').update(raw).digest('hex'),
  'b8852b451f14dd639f10892163b8f866c374a5e056b7f0d1088a2a1479ffe80a');
const max = 9223372036854775807n;
const formats = [
  '100!L:!','100!N:!','11!!!:!','100!!:!','1!!!!:!','!!!!!:!',
  '0!!!!:!','0!0!!:!','0!10!:0','0!10!:7','0!10!:19','0!10!:'+max,
  '0!11!:!','0!1!!:!','0!10!:!','1010L:5','1011L:!','101!L:!','10!!L:!',
];
const normal = formats[0];
const required = new Set();
for (const start of ['0','1','!']) for (const kind of formats) required.add(start+'\t-:'+kind);
for (const a of formats) for (const b of formats)
  required.add('!\t-:'+normal+';0:'+a+';0:'+b);
for (const parent of [0,1,2,3,15,4]) for (const child of formats) for (const sibling of [9,5])
  required.add('!\t-:'+normal+';0:'+formats[parent]+';0:'+formats[sibling]+';1:'+child);
const nested = [9,0,2,1,5].map(i=>formats[i]);
for (const outer of nested) for (const middle of nested) for (const inner of nested)
  required.add('!\t-:'+normal+';0:'+outer+';1:'+middle+';2:'+inner+';3:'+formats[11]+';0:'+formats[10]);
assert.equal(required.size,771);

const stats = {cases:0,nodes:0,events:0,errors:0,success:0,overflow:0,files:0,
  skippedDirs:0,skippedFiles:0,unlisted:0};
const errors = {};
class Failed extends Error {}
function compare(start,tree,expectedTrace,expectedResult) {
  assert.match(start,/^[01!]$/u);
  const children = [];
  const nodes = tree.split(';').map((token,id)=>{
    const fields = token.split(':');
    assert.equal(fields.length,3);
    const [parent,bits,length] = fields;
    assert.match(bits,/^[01!]{4}[LN!]$/u);
    assert.ok(length==='!' || (/^\d+$/u.test(length) && BigInt(length)<=max));
    children[id] = [];
    if (id===0) assert.equal(parent,'-');
    else {
      assert.ok(/^\d+$/u.test(parent) && Number(parent)<id);
      children[Number(parent)].push(id);
    }
    return {bits,length};
  });
  assert.ok(nodes.length<=9); // This reference consumes only the locked finite matrix.
  const trace = [];
  let bytes = 0n;
  const seen = {files:0,skippedDirs:0,skippedFiles:0,unlisted:0};
  function probe(op,id,value) {
    const key = op+id;
    trace.push(key);
    if (value==='!') throw new Failed(key);
    return value;
  }
  function visit(id) {
    const {bits,length} = nodes[id];
    const directory = probe('D',id,bits[0])==='1';
    if (directory) {
      if (probe('E',id,bits[1])==='1') {
        seen.skippedDirs++;
        return;
      }
    } else if (id===0 && probe('R',id,start)!=='1') return;
    if (probe('F',id,bits[2])==='1') {
      if (probe('S',id,bits[3])==='1') seen.skippedFiles++;
      else {
        bytes+=BigInt(probe('B',id,length));
        seen.files++;
      }
    }
    if (!directory) return;
    if (probe('L',id,bits[4])==='N') seen.unlisted++;
    else for (const child of children[id]) visit(child);
  }
  let result;
  try {
    visit(0);
    result = BigInt.asIntN(64,bytes).toString();
    stats.success++;
    if (bytes>max) stats.overflow++;
    for (const [key,value] of Object.entries(seen)) stats[key]+=value;
  } catch(error) {
    if (!(error instanceof Failed)) throw error;
    result = '!'+error.message;
    stats.errors++;
    const op = error.message[0];
    errors[op] = (errors[op]??0)+1;
  }
  stats.cases++;
  stats.nodes+=nodes.length;
  stats.events+=trace.length;
  assert.equal(trace.join(','),expectedTrace,tree);
  assert.equal(result,expectedResult,tree);
}
const [header,...rows] = raw.trimEnd().split('\n');
assert.equal(header,'startFile\ttree\ttrace\tresult');
const keys = new Set();
for (const line of rows) {
  const cells = line.split('\t');
  assert.equal(cells.length,4);
  const key = cells[0]+'\t'+cells[1];
  assert.ok(!keys.has(key));
  keys.add(key);
  required.delete(key);
  compare(...cells);
}
assert.equal(required.size,0);
assert.deepEqual(stats,{cases:794,nodes:2897,events:7557,errors:475,success:319,overflow:19,
  files:372,skippedDirs:79,skippedFiles:53,unlisted:79});
assert.deepEqual(errors,{L:76,E:76,D:131,S:73,F:73,B:37,R:9});
console.log(JSON.stringify({sizeOf:stats,errors,sourceKotlin:'2.4.21',fixtureKotlin:'2.3.20',status:'ok'}));
