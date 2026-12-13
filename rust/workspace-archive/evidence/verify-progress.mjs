// Node 24; the inputs are the pinned public release and fixed synthetic events.
// Uses signed BigInt nanoseconds, never performance.now(), a file provider or a timer.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { resolve, sep } from 'node:path';
await import('./verify-streams.mjs');

const root = realpathSync(process.argv[2]);
function source(name, blob) {
  const file = realpathSync(resolve(root, name));
  assert.ok(file.startsWith(root + sep));
  const bytes = readFileSync(file);
  assert.equal(createHash('sha1').update('blob ' + bytes.length + '\0').update(bytes).digest('hex'), blob, name);
  return bytes.toString('utf8');
}
const spec = JSON.parse(readFileSync(new URL('./contract.json', import.meta.url), 'utf8'));
function pinned(basename) {
  const list = Object.entries(spec.source.gitBlobs).filter(([path]) => path.endsWith('/' + basename));
  assert.equal(list.length, 1);
  return source(...list[0]);
}
const arc = pinned('WorkspaceArchive.kt');
const order = [
  'var lastAt = 0L', 'if (onProgress == null) return', 'val now = System.nanoTime()',
  'if (force || lastAt == 0L || now - lastAt >= 80_000_000L)', 'lastAt = now', 'onProgress(count, bytes)',
  'progress(0, size)', 'checkActive()', 'visit(zip, limits, checkActive, tree, ::progress)',
  'val roots = tree.children(tagged)', 'checkActive()', 'check(root.listFiles()',
  'for (entry in zip.entries().asSequence())', 'checkActive()', 'count++',
  'if (name.isEmpty() && isDir && entry.size == 0L) continue',
  'progress(count, total + n, false)', 'require(bytes == entry.size && crc.value == entry.crc)',
  'total += bytes', 'progress(count, total, false)', 'progress(count, total, true)',
  'private inline fun copyBytes(', 'checkActive()', 'val read = source.read(buffer)',
  'if (read < 0) return bytes', 'beforeWrite(bytes)', 'crc?.update(buffer, 0, read)',
  'output?.write(buffer, 0, read)',
];
let cursor = 0;
for (const needle of order) {
  const found = arc.indexOf(needle, cursor);
  assert.ok(found >= cursor, needle);
  cursor = found + needle.length;
}
assert.equal(spec.archive.limits.progressThrottleNs, 80000000);
const vm = pinned('WorkspaceViewModel.kt');
for (const fragment of ['archiveImport?.cancel()', 'workspace_archive_preparing',
  'Formatter.formatShortFileSize(context, bytes)', 'if (entries == 0)', 'workspace_archive_reading, size',
  'workspace_archive_progress, entries, size', 'GithubImportProgress(label, null)',
  '_githubImportProgress.value = null', 'archiveImport = null']) assert.ok(vm.includes(fragment), fragment);
assert.ok(pinned('WorkspaceManager.kt').includes('{ caller.ensureActive() }, onProgress)'));
assert.ok(pinned('WorkspaceImportDialog.kt').includes('enabled = !state.importInProgress || state.importMode == ProjectImportMode.LOCAL'));
assert.ok(pinned('WorkspaceImportProgress.kt').includes('progress = clonePercent?.let'));
for (const [folder, oid] of [['values','6bee7ef4ff8e126f849d67fd39b224997dd99e31'],
  ['values-en','1584d70bb107d0363d39ec4419d9a881a5451fa1']]) {
  const xml = source('feature/workspace/src/main/res/' + folder + '/strings.xml', oid);
  for (const key of ['preparing','reading','progress','import_in_progress']) {
    assert.ok(xml.includes('name="workspace_archive_' + key + '"'));
  }
}

const raw = readFileSync(new URL('./progress.tsv', import.meta.url), 'utf8').replaceAll('\r\n','\n');
assert.equal(createHash('sha256').update(raw).digest('hex'),
  'a185ef4fddc6ec58437e48e89882f08c814d37bba073fe6afccaf423f6dfeaf1');
const totals = {cases: 0, events: 0, clockReads: 0, callbacks: 0, polls: 0, forced: 0};
const ends = {};
const ids = new Set();
for (const line of raw.trimEnd().split('\n').slice(1)) {
  const [id, listener, trace, clockReads, calls, end] = line.split('\t');
  assert.ok(!ids.has(id));
  ids.add(id);
  totals.cases++;
  let last = 0n, input = 0, bytes = 0, entries = 0, clocks = 0, pending = false, member = false;
  let stopped = '';
  const observed = [];
  for (const [i, token] of trace.split(',').entries()) {
    assert.equal(stopped, '', id);
    totals.events++;
    const [point, effect] = token.split('!');
    const [op, t] = point.split('@');
    const poll = {r: member ? 'member' : 'input', o: 'visit', n: 'entry', a: 'after'}[op];
    if (poll) {
      totals.polls++;
      if (pending) { stopped = 'cancel-' + poll; continue; }
    }
    if (op === 'n') entries++;
    if (op === 'f') member = true;
    if (op === 'v') member = false;
    if (op === 'c') pending = true;
    if (op === 'x') stopped = 'operation-fail';
    if (op === 'k') stopped = 'operation-cancel';
    if (op === 'a') stopped = 'passed';
    const block = op.startsWith('+');
    if (block) {
      if (member) bytes += Number(op.slice(1)); else input += Number(op.slice(1));
    }
    assert.equal(t !== undefined, block || ['z','d','v'].includes(op), id);
    if (!t || listener === '0') continue;
    const now = BigInt(t);
    assert.equal(now, BigInt.asIntN(64, now));
    clocks++;
    if (op !== 'z' && last !== 0n && BigInt.asIntN(64, now - last) < 80000000n) continue;
    last = now;
    if (op === 'z') totals.forced++;
    observed.push([i+1,entries,entries === 0 ? input : bytes].join(':'));
    if (effect === 'c') pending = true;
    if (effect === 'x') stopped = 'listener-fail';
    if (effect === 'k') stopped = 'listener-cancel';
  }
  assert.equal(stopped, end, id);
  assert.equal(observed.join(',') || '-', calls, id);
  assert.equal(clocks, Number(clockReads), id);
  totals.clockReads += clocks;
  totals.callbacks += observed.length;
  ends[end] = 1 + (ends[end] ?? 0);
}
assert.equal(ids.size, 136);
console.log(JSON.stringify({progress:totals, ends, resourceBlobs:2, status:'ok'}));
