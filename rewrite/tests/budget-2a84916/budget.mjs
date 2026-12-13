// Compare byte commitments and name sets, not build/test execution. No subprocesses or network.
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { names as previous, compare as prior } from '../post018-budget/budget.mjs';

const sha = data => createHash('sha256').update(data).digest('hex');
const check = condition => { if (!condition) throw Error('input mismatch'); };
const pinned = (file, digest) => {
  const data = readFileSync(new URL(file, import.meta.url));
  check(sha(data) === digest);
  return data;
};
const snapshot = JSON.parse(pinned('./snapshot.json',
  '0f5791854f344e22d373e98398c0abb63068a3022df6220ad76beebd9aeb6d03'));
const inputs = {source:snapshot.sourceSha256, tree:snapshot.productTreeSha256};
const scope = Object.freeze({commit:snapshot.commit, newReleaseVersion:null,
  testsExecuted:false, logsVerified:false, apk:null, deviceVerified:false});
const lines = bytes => {
  check(bytes instanceof Uint8Array && bytes.length > 0 && bytes.length <= 512 * 1024);
  const s = new TextDecoder('utf-8', {fatal:true, ignoreBOM:true}).decode(bytes);
  check(s.endsWith('\n') && !s.includes('\r'));
  return s.slice(0,-1).split('\n');
};

function extend(kind, previousDigest, extraDigest, inventory) {
  const old = pinned('../../build-attempts/ide-preview-ac98835/' +
    (kind === 'rust' ? 'rust-' : '') + 'test-results.tsv', previousDigest);
  check(prior(kind, old).state === 'row-set-only');
  const extra = lines(pinned('./' + kind + '-delta.tsv', extraDigest));
  const keys = [...previous[kind], ...extra].sort((a,b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));
  check(extra.length === inventory.added && previous[kind].length === inventory.old);
  check(new Set(keys).size === keys.length && keys.length === inventory.total);
  check(sha(keys.join('\n') + '\n') === inventory.rowsSha256);
  return Object.freeze(keys);
}
export const names = Object.freeze({
  flutter:extend('flutter', '59460d4c04a6219acdef413a8f2b538dfc6d382fb5cabef962b5005faa332f12',
    '74fd4b571aab9f900c2ae0fd55ffe06ae118b90d1cf3d5eea241d53ae759be3c', snapshot.expectedFlutter),
  rust:extend('rust', '6da221f9be6e8f0799714db3545528ddc1107662f3d4729d0dec338eb14840ab',
    '32f25360f19868d7d29a3630c59e7189d8dff37109f8468a8279a571051bdc0a', snapshot.rustDeclarations),
});
const count = (rows, prefix) => rows.filter(row => row.startsWith(prefix)).length;
export function plan() {
  return {...scope, state:'names-only', files:snapshot.files,
    flutter:{ui:count(names.flutter,'ui\t'), app:count(names.flutter,'app\t'),
      diagnostics:count(names.flutter,'diagnostics\t'), total:names.flutter.length},
    rustDeclarations:{agentCore:count(names.rust,'agent-core\t'), bridge:count(names.rust,'android-bridge\t'),
      archive:count(names.rust,'workspace-archive\t'), total:names.rust.length,
      includedExampleCases:count(names.rust,'agent-core\texample:session_probe\t'),
      separateCompileFailFences:snapshot.rustDeclarations.compileFailDocFences.length}};
}

export function compare(kind, bytes) {
  if (Object.hasOwn(inputs, kind)) {
    check(bytes instanceof Uint8Array && bytes.length <= 512 * 1024);
    return {...scope, kind, state:sha(bytes) === inputs[kind] ? 'digest-only' : 'review-required'};
  }
  check(kind === 'flutter' || kind === 'rust');
  prior(kind, bytes); // Validate the same strict TSV syntax, duplication and result rules.
  const rows = lines(bytes).slice(1);
  check(rows.every(row => !/[\x00-\x08\x0a-\x1f\x7f]/.test(row)));
  const got = new Set(rows.map(row => row.slice(0,-5)));
  const missing = names[kind].filter(key => !got.has(key));
  const extra = got.size - (names[kind].length - missing.length);
  return {...scope, kind, state:missing.length || extra ? 'review-required' : 'row-set-only',
    expected:names[kind].length, missing, extra};
}

if (import.meta.main) {
  try {
    let result;
    if (process.argv.length === 2) result = plan();
    else {
      check(process.argv.length === 3);
      const chunks = [];
      let size = 0;
      for await (const b of process.stdin) { size += b.length; check(size <= 512*1024); chunks.push(b); }
      result = compare(process.argv[2], Buffer.concat(chunks));
    }
    console.log(JSON.stringify(result));
    if (result.state === 'review-required') process.exitCode = 2;
  } catch {
    console.log(JSON.stringify({...scope, state:'invalid'}));
    process.exitCode = 1;
  }
}
