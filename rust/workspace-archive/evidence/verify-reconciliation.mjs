// Node 24. Public source pins and inert synthetic observations only.
// There is no connection to Room, a project directory, or an archive provider.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-projection.mjs');

const local = file => readFileSync(new URL(file, import.meta.url), 'utf8').replaceAll('\r\n','\n');
const root = realpathSync(process.argv[2]);
const pins = JSON.parse(local('contract.json')).source.gitBlobs;
const path = Object.keys(pins).find(p=>p.endsWith('/WorkspaceManager.kt'));
assert.equal(pins[path], 'baf1abe5b45cf128c7129cf8973d58c9835b7173');
const resolved = realpathSync(resolve(root,path));
assert.ok(resolved.startsWith(root+sep));
const bytes = readFileSync(resolved);
assert.equal(createHash('sha1').update('blob '+bytes.length+'\0').update(bytes).digest('hex'), pins[path]);
const lines = bytes.toString('utf8').split('\n');
function at(line,needle){
  assert.ok(lines[line-1].includes(needle), 'WorkspaceManager.kt:'+line);
}
at(215,'check(workspaceDao.findByName(safeName) == null)');
at(236,'File(base, relative).canonicalFile');
at(239,'it.name != safeName && runCatching { File(it.path).canonicalFile == directory }.getOrDefault(false)');
at(241,'该目录已关联其他工程');
at(250,'template != ProjectTemplate.EMPTY || templateId.isNotBlank()');
at(254,'File(directory, UNLINKED_MARKER).delete()');
at(333,'storage == WorkspaceStorage.INTERNAL && !existed');
at(335,'WorkspaceEntity(safeName, directory.absolutePath, System.currentTimeMillis(), ownsDirectory)');
at(457,'entity.ownsDirectory && directory.exists()');
at(460,'WorkspaceProjectIndex.unlink(directory)');
at(548,'WorkspaceArchive.hasPendingImport(directory)');
at(658,'workspaceDao.findByName(safeName)');
at(661,'isInside(base, old.canonicalFile) && old.canonicalFile == old.absoluteFile');
at(662,'Files.notExists(old.toPath(), NOFOLLOW_LINKS)');
at(668,'directory == directory.canonicalFile && isInside(base, directory) && directory != base)');
at(670,'it.name != safeName && runCatching { File(it.path).canonicalFile == directory }.getOrDefault(false)');
at(677,'Files.isDirectory(directory.toPath(), NOFOLLOW_LINKS) && directory.list()?.isEmpty() == true');
at(680,'materialize(directory, !existed)');
at(687,'WorkspaceEntity(safeName, directory.path, System.currentTimeMillis(), !existed)');

const raw = local('reconciliation.tsv');
assert.equal(createHash('sha256').update(raw).digest('hex'),
  '15414424b666f9f25a74c7f00a507f9c958fef2372f346624fec11f261a94719');
const required = new Set();
for (const claim of '-TEMASU') {
  for (const others of ['-','T','U','UT']) {
    for (const exact of [0,1]) {
      for (const flags of [0,1,2,4,8,16]) required.add([claim,others,exact,flags].join('/'));
    }
  }
}
for (const others of ['EUS','TUT']) {
  for (let flags=0;flags<32;flags++) required.add(['-',others,1,flags].join('/'));
}
const totals = {cases:0,link:{},archive:{},staleNameAtInputBoundary:0};
for (const line of raw.trimEnd().split('\n').slice(1)) {
  const [claim, others, exact, flags, link, archive] = line.split('\t');
  assert.ok(required.delete([claim,others,exact,flags].join('/')),line);
  const duplicate = others.includes('T');
  const expectedLink = claim !== '-' ? 'name-io' : duplicate ? 'duplicate-io' : 'before-marker';
  let expectedArchive = 'before-input';
  if (claim === 'U') expectedArchive = 'lookup-io';
  else if (claim !== '-' && claim !== 'M') expectedArchive = 'name-io';
  else if (exact === '0') expectedArchive = 'canonical-io';
  else if (duplicate) expectedArchive = 'duplicate-io';
  else if (Number(flags)!==0) expectedArchive = 'nonempty-io';
  assert.equal(link,expectedLink,line);
  assert.equal(archive,expectedArchive,line);
  totals.cases++;
  totals.link[link] = (totals.link[link] ?? 0) + 1;
  totals.archive[archive] = (totals.archive[archive] ?? 0) + 1;
  if (archive==='before-input' && link==='name-io') totals.staleNameAtInputBoundary++;
}
assert.equal(required.size,0);
assert.equal(totals.cases,400);
assert.equal(totals.staleNameAtInputBoundary,2);
console.log(JSON.stringify({registrationChecks:totals,status:'ok'}));
