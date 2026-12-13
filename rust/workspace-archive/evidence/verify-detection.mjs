// Node 24. Independent replay of synthetic source-locked display type decisions.
// Read only pinned public source and these checked-in fixtures.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-reconciliation.mjs');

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
manager(548,'!directory.isDirectory || WorkspaceArchive.hasPendingImport(directory)');
manager(549,'val type = detectProjectType(directory)');
manager(564,'readProjectTypeMetadata(directory)?.let { return it }');
manager(566,'"pubspec.yaml").exists() -> ProjectType.FLUTTER');
manager(567,'"settings.gradle.kts").exists() ||');
manager(568,'"app/build.gradle.kts").exists() ||');
manager(569,'"build.gradle").exists() -> ProjectType.ANDROID');
manager(571,'"apk-info.properties").isFile ||');
manager(572,'it.isFile && it.extension.equals("apk", ignoreCase = true)');
manager(573,'"unpacked").isDirectory && File(directory, "unpacked").listFiles().orEmpty()');
manager(574,'it.isFile && it.name.startsWith("classes") && it.extension == "dex"');
manager(575,'else -> ProjectType.GENERAL');
manager(719,'WorkspaceProjectIndex.field(directory, "type")');
manager(720,'ProjectType.entries.firstOrNull { it.name == type }');
const index = pinned('WorkspaceProjectIndex.kt','c2ad8059325b70531e9c348dc9ef7f6d697e2cc9');
index(14,'MAX_METADATA_CHARS = 8192');
index(76,'probe(directory, directory.resolve(METADATA), MAX_METADATA_CHARS)');
index(77,'.firstOrNull { it.startsWith("$key=") }?.substringAfter(\'=\')?.trim()');
const tests = pinned('WorkspaceManagerTest.kt','f5a7bce536590c7dbb5873b4ee9e86efd040ff44');
tests(427,'manifestProjectTypeIsPersistedWithoutStructureGuessing');
tests(447,'assertEquals(ProjectType.ANDROID, result.getOrNull()?.projectType)');
tests(516,'repo-main/pubspec.yaml');
tests(524,'assertEquals(ProjectType.GENERAL, rediscovered.projectType)');

const fixture = local('detection.tsv');
assert.equal(createHash('sha256').update(fixture).digest('hex'),
  '2b8ddfa74ce69cc043bf9ce363a9a5824b1721f1fa230ad44c82a7f1c218807a');
const text = s => s.replaceAll('\\r','\r').replaceAll('\\n','\n').replaceAll('\\t','\t')
  .replaceAll('\\uFEFF','\ufeff').replaceAll('\\u0020',' ').replaceAll('\\u00A0','\u00a0');
const types = ['ANDROID','FLUTTER','REVERSE','GENERAL'];
const trim = value => value.replace(/^[\p{Z}\t-\r\x1c-\x1f]+|[\p{Z}\t-\r\x1c-\x1f]+$/gu,'');
function markerType(raw) {
  if (raw==='-' || raw==='!') return null;
  const field = text(raw).slice(0,8192).split(/[\r\n]/u).find(line=>line.startsWith('type='));
  const kind = field===undefined ? null : trim(field.slice(5));
  return types.includes(kind) ? kind : null;
}
const extension = name => name.includes('.') ? name.slice(name.lastIndexOf('.')+1) : '';
const apk = name => /^apk$/iu.test(extension(name));
const dex = name => name.startsWith('classes') && extension(name)==='dex';
function listing(raw) {
  if (raw==='-' || raw==='!' || raw==='[]') return [];
  return raw.split(',').map(child=>{
    const name = text(child.slice(1));
    assert.ok(!['','.','..'].includes(name) && !/[\/\0]/u.test(name));
    assert.match(child[0],/^[01!]$/u);
    return [child[0],name];
  });
}
class Failed extends Error {}
function replay(metadata,flags,root,unpacked) {
  assert.match(flags,/^[01!]{6}$/u);
  const trace = ['M'];
  function probe(signal,code) {
    trace.push(signal);
    if (code==='!') throw new Failed(signal);
    return code==='1';
  }
  function scan(signal,raw,predicate) {
    probe(signal,raw);
    return listing(raw).some(([flag,name],i)=>probe(signal.toLowerCase()+i,flag) && predicate(name));
  }
  function decide() {
    const exact = markerType(metadata);
    if (exact!==null) return exact;
    if (probe('P',flags[0])) return 'FLUTTER';
    if (probe('S',flags[1]) || probe('A',flags[2]) || probe('B',flags[3])) return 'ANDROID';
    if (probe('I',flags[4]) || scan('R',root,apk) ||
        (probe('D',flags[5]) && scan('U',unpacked,dex))) return 'REVERSE';
    return 'GENERAL';
  }
  try { return [trace,decide()]; } catch (error) {
    if (!(error instanceof Failed)) throw error;
    return [trace,'!'+error.message];
  }
}

const required = new Set();
for (const metadata of ['-','type=UNKNOWN',...types.map(kind=>'type='+kind)]) {
  for (let mask=0;mask<128;mask++) {
    const bit = i=>(mask >> i)&1;
    required.add([metadata,[0,1,2,3,4,6].map(bit).join(''),
      bit(5)?'1fixture.apk':'[]',bit(6)?'1classes.dex':'[]'].join('\t'));
  }
}
assert.equal(required.size,768);
const seen = new Set();
const totals = {cases:0,observations:0,failures:0,injections:0,pairs:0,
  ANDROID:0,FLUTTER:0,REVERSE:0,GENERAL:0};
const [header,...rows] = fixture.trimEnd().split('\n');
assert.equal(header,'marker\tflags\troot\tunpacked\ttrace\tresult');
for (const row of rows) {
  const cells = row.split('\t');
  assert.equal(cells.length,6);
  const inputs = cells.slice(0,4);
  const key = inputs.join('\t');
  assert.ok(!seen.has(key),key);
  seen.add(key);
  required.delete(key);
  const [trace,result] = replay(...inputs);
  assert.equal(trace.join(','),cells[4],key);
  assert.equal(result,cells[5],key);
  totals.cases++;
  totals.observations+=trace.length;
  totals.injections+=8+listing(inputs[2]).length+listing(inputs[3]).length;
  totals.pairs+=Math.max(0,trace.length-2);
  if (result.startsWith('!')) totals.failures++;
  else totals[result]++;
}
assert.equal(required.size,0);
assert.deepEqual(totals,{cases:950,observations:2803,failures:17,injections:8544,pairs:1421,
  ANDROID:244,FLUTTER:267,REVERSE:171,GENERAL:251});
// Compare all substitutions to the sets recorded from JRE 21 Kotlin ignoreCase.
const accepted = [[],[],[]];
for (let i=0;i<3;i++) for (let unit=0;unit<65536;unit++) {
  const label = Array.from('apk');
  label[i] = String.fromCharCode(unit);
  if (apk('x.'+label.join(''))) accepted[i].push(unit);
}
assert.deepEqual(accepted,[[0x41,0x61],[0x50,0x70],[0x4b,0x6b,0x212a]]);
console.log(JSON.stringify({projectType:totals,apkSubstitutions:196608,status:'ok'}));
