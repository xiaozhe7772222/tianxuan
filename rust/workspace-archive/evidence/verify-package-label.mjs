// Node 24. Independent replay of synthetic source-locked display-label decisions.
// Read only pinned public source and these checked-in fixtures.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-detection.mjs');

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
manager(550,'extractPackageName(directory, type)');
manager(579,'private fun extractPackageName(directory: File, type: ProjectType): String');
manager(583,'"app/build.gradle.kts").takeIf { it.exists() }');
manager(584,'?: File(directory, "app/build.gradle").takeIf { it.exists() }');
manager(585,'appBuild?.let { WorkspaceProjectIndex.probe(directory, it) }');
manager(586,'(?:namespace|applicationId)\\s*=\\s*["\']([^"\']+)["\']');
manager(590,'File(directory, "pubspec.yaml").takeIf { it.exists() }');
manager(591,'name:\\s*([a-zA-Z0-9_]+)');
manager(595,'WorkspaceProjectIndex.probe(directory, File(directory, "apk-info.properties"))');
manager(596,'packageName\\s*=\\s*(.+)');
manager(596,'?.get(1)?.trim() ?: ""');
manager(598,'ProjectType.GENERAL -> ""');
manager(600,'}.getOrDefault("")');
const index = pinned('WorkspaceProjectIndex.kt','c2ad8059325b70531e9c348dc9ef7f6d697e2cc9');
index(13,'MAX_PROBE_CHARS = 256 * 1024');
index(61,'Files.isRegularFile(file.toPath(), NOFOLLOW_LINKS)');
index(62,'file.canonicalFile.toPath().startsWith(directory.canonicalFile.toPath())');
index(63,'Files.newInputStream(file.toPath(), NOFOLLOW_LINKS)');
index(64,'CharArray(minOf(maxChars, file.length().coerceIn(1L, maxChars.toLong()).toInt()))');
index(68,'if (read <= 0) break');
index(71,'String(chars, 0, n)');
index(73,'}.getOrNull()');

const fixture = local('package-label.tsv');
assert.equal(createHash('sha256').update(fixture).digest('hex'),
  '9ecbd0fe8e10dc3e8986303b29911e915106f21d34e3330c5d8cb4a923c2a52e');
const cap = 256 * 1024;
const simple = new Map([['k',"namespace='K'"],['g',"applicationId='G'"],
  ['y','name: Y'],['i','packageName=I'],['.','other'],['?','']]);
function text(token) {
  if (simple.has(token)) return simple.get(token);
  const match = /^@([0-9]+):(_|-?[0-9]+):((?:[a-f0-9]{4})+)$/u.exec(token);
  assert.ok(match,token);
  const pad = Number(match[1]);
  assert.ok(pad<=cap+1);
  const raw = 'x'.repeat(pad)+Buffer.from(match[3],'hex').swap16().toString('utf16le');
  // Under normal UTF-8 encoding byte length is at least the number of UTF-16 units.
  if (match[2]==='_') return raw.slice(0,cap);
  const n = BigInt(match[2]);
  assert.ok(BigInt.asIntN(64,n)===n);
  return raw.slice(0,n<1n?1:n>BigInt(cap)?cap:Number(n));
}
function encoded(label) {
  return Buffer.from(label,'utf16le').swap16().toString('hex') || '-';
}
const trim = value => value.replace(/^[\p{Z}\t-\r\x1c-\x1f]+|[\p{Z}\t-\r\x1c-\x1f]+$/gu,'');
function replay([kind,k,g,y,i]) {
  let trace = '';
  function read(id,token) {
    trace+=id.toLowerCase();
    return text(token);
  }
  function decide() {
    switch (kind) {
      case 'ANDROID': {
        trace+='K';
        let token = k, id='K';
        if (token==='-') {
          trace+='G';
          token=g;
          id='G';
        }
        if (token==='!' || token==='-') return '';
        return /(?:namespace|applicationId)[\t-\r ]*=[\t-\r ]*["']([^"']+)["']/u.exec(read(id,token))?.[1] ?? '';
      }
      case 'FLUTTER':
        trace+='Y';
        if (y==='!' || y==='-') return '';
        return /name:[\t-\r ]*([a-zA-Z0-9_]+)/u.exec(read('Y',y))?.[1] ?? '';
      case 'REVERSE':
        return trim(/packageName[\t-\r ]*=[\t-\r ]*([^\r\n\u0085\u2028\u2029]+)/u.exec(read('I',i))?.[1] ?? '');
      case 'GENERAL':
        return '';
      default:
        throw new Error('unexpected type');
    }
  }
  const label = decide();
  return [trace||'-',encoded(label)];
}

const types = ['ANDROID','FLUTTER','REVERSE','GENERAL'];
const possible = id => ['-','!','?','.',id];
const required = new Set();
for (const type of types) for (const k of possible('k')) for (const g of possible('g'))
  for (const y of possible('y')) for (const i of ['?','.','i'])
    required.add([type,k,g,y,i].join('\t'));
assert.equal(required.size,1500);
const seen = new Set();
const totals = {cases:0,observations:0,nonempty:0,ANDROID:0,FLUTTER:0,REVERSE:0,GENERAL:0};
const [header,...rows] = fixture.trimEnd().split('\n');
assert.equal(header,'type\tkts\tgroovy\tyaml\tinfo\ttrace\tlabelHex');
for (const row of rows) {
  const cells = row.split('\t');
  assert.equal(cells.length,7);
  const inputs = cells.slice(0,5);
  const key = inputs.join('\t');
  assert.ok(!seen.has(key),key);
  seen.add(key);
  required.delete(key);
  const [trace,label] = replay(inputs);
  assert.equal(trace,cells[5],key);
  assert.equal(label,cells[6],key);
  totals.cases++;
  totals[inputs[0]]++;
  if (trace!=='-') totals.observations+=trace.length;
  if (label!=='-') totals.nonempty++;
}
assert.equal(required.size,0);
assert.deepEqual(totals,{cases:1784,observations:2194,nonempty:511,
  ANDROID:486,FLUTTER:435,REVERSE:488,GENERAL:375});
const sets = [[],[],[],[]];
for (let unit=0;unit<65536;unit++) {
  const ch=String.fromCharCode(unit);
  if (/[\t-\r ]/u.test(ch)) sets[0].push(unit);
  if (!/[^\r\n\u0085\u2028\u2029]/u.test(ch)) sets[1].push(unit);
  if (/[a-zA-Z0-9_]/u.test(ch)) sets[2].push(unit);
  if (trim(ch)==='') sets[3].push(unit);
}
const range=(first,last)=>Array.from({length:last-first+1},(_,n)=>first+n);
assert.deepEqual(sets,[
  [...range(9,13),32],[10,13,133,8232,8233],
  [...range(48,57),...range(65,90),95,...range(97,122)],
  [...range(9,13),...range(28,32),160,5760,...range(8192,8202),8232,8233,8239,8287,12288],
]);
console.log(JSON.stringify({packageLabel:totals,jvmClassChecks:262144,status:'ok'}));
