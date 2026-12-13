// ac98835 input plan. The two scopes must never be added together as Flutter cases.
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { baseline, compare as prior } from '../preview-post018-plan/plan.mjs';

const digest = b => createHash('sha256').update(b).digest('hex');
const check = x => { if (!x) throw Error('invalid test inventory'); };
const lines = b => {
  check(b instanceof Uint8Array && b.length > 0 && b.length <= 512 * 1024);
  const s = new TextDecoder('utf-8', {fatal: true, ignoreBOM: true}).decode(b);
  check(s.endsWith('\n') && !s.includes('\r'));
  return s.slice(0, -1).split('\n');
};
function rows(file, sha) {
  const b = readFileSync(new URL(file, import.meta.url));
  check(digest(b) === sha);
  return lines(b);
}
const { old, more } = baseline();
const delta = rows('./flutter-delta.tsv', 'ca155664b008595130e73d1f2fd29156a6860f39ae8bb08be8337c00b8700240');
const flutter = [...[...old, ...more].map(s => s.slice(0, -5)), ...delta].sort();
const rust = rows('./rust-declarations.tsv', 'ceb40189405965fe939d4be71e00c6108374be1da908b33be830b7d410219d6f');
check(digest(flutter.join('\n') + '\n') === '2ae8b5bd6a58d447ae8593d3e9e3724263f683be63e795253a7c297d5e1a89c4');
check(new Set(flutter).size === 463 && flutter.length === 463 && new Set(rust).size === 172 && rust.length === 172);
export const names = Object.freeze({flutter: Object.freeze(flutter), rust: Object.freeze(rust)});
const count = (rows, prefix) => rows.filter(s => s.startsWith(prefix + '\t')).length;
const base = {source:'ac9883508685717e4e490009c24c1fcad10776c1',
  testsExecuted:false, logsVerified:false, apk:null, deviceVerified:false};
export function plan() {
  return {...base, state:'names-only', flutter:{ui:count(flutter,'ui'), app:count(flutter,'app'),
    diagnostics:count(flutter,'diagnostics'), total:flutter.length},
    rustDeclarations:Object.fromEntries(['agent-core','android-bridge','workspace-archive'].map(k=>[k,count(rust,k)]))};
}

// Compare normalized result tables, not a raw log and never from a caller-supplied count.
export function compare(group, bytes) {
  check(group === 'flutter' || group === 'rust');
  if (group === 'flutter') prior(bytes);
  const [header, ...data] = lines(bytes);
  check(header === (group === 'flutter' ? 'suite\tfile\ttest\tresult' : 'crate\ttarget\ttest\tresult'));
  const got = new Set();
  for (const row of data) {
    const [a,b,c,d,...rest] = row.split('\t');
    const key = [a,b,c].join('\t');
    check(a && b && c && d === 'pass' && !rest.length && !got.has(key));
    got.add(key);
  }
  const expected = new Set(names[group]);
  const missing = [...expected].filter(k=>!got.has(k));
  const extra = [...got].filter(k=>!expected.has(k)).length;
  return {...base, group, state:missing.length || extra ? 'review-required' : 'row-set-only',
    expected:expected.size, missing, extra};
}

if (import.meta.main) {
  try {
    let result;
    if(process.argv.length===2) result=plan();
    else {
      check(process.argv.length===3);
      const chunks=[]; let size=0;
      for await(const chunk of process.stdin) { size+=chunk.length;check(size<=512*1024);chunks.push(chunk); }
      result=compare(process.argv[2], Buffer.concat(chunks));
    }
    console.log(JSON.stringify(result));
    if (result.state==='review-required') process.exitCode=2;
  } catch { console.log(JSON.stringify({...base,state:'invalid'})); process.exitCode=1; }
}
