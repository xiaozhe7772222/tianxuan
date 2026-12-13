// Narrow pre-build check: no checkout, dependency resolution, hooks or build.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  closeSync, constants, fstatSync, lstatSync, openSync, readFileSync,
  readdirSync, realpathSync,
} from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

export const BASE = '5edcdc0e342a4a1d804b4ac64fcf599199ae45df';
const BASE_VERSION = '0.1.3+4';
export const REVIEW = Object.freeze({
  commit: '11eac7c44c15273806a609ec3ec5b0b831b3bcef',
  ui: '9e9f6da684475dbebb7b221afb9b036cc2857c29',
  workspace: 'b124a5e4edc4087cf4c309ad48b5c3b2664bdcaa',
  version: '0.1.4+5',
});
const CANDIDATE_TREE = '41eb218392eb16b46877aba20e9af62a05aff8fbaa24fead5b3d7b48fbfb0ccd';
const CANDIDATE_LEDGER = '8ce2048493a38a57657e27500416b648c04ca91b47759b4a489f8db4f85cd48e';
const BASE_TREE = 'ac2bf8cf46987dac86ed182f2f6e6a8cf9c3d18dc19fb761422bc6329d4f6565';
const BASE_LEDGER = '587a78412c594f18910ec2fdab4e4aec170c9f3754bcce46d87b7baea03bdb15';
const BASE_PUBSPEC = '6640d214a050a01096f1429f3cf91912eb0edf63673a60d355a2901d29e3fa18';
const UI13_LEDGER = '3a6f262d3890f2e33b9dd104f990715ec6be4c16aba5366d4760efa46c8e86a6';
const UI = 'flutter/tianxuan_flutter_ui';
const APP = 'tablet_app';
const PUBSPEC = APP + '/pubspec.yaml';
const ROOTS = [UI, APP, 'rust/agent-core', 'rust/android-bridge'];
const APP_FEATURE = ['lib', 'test', 'diagnostics'].map(x => APP + '/' + x);
const MAX_TREE = 4 * 1024 * 1024;
const MAX_FILES = 4096;
const MAX_FILE = 16 * 1024 * 1024;
const MAX_TOTAL = 128 * 1024 * 1024;
const OID = /^[a-f0-9]{40}$/;
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const gitBlob = bytes => createHash('sha1').update('blob ' + bytes.length + '\0').update(bytes).digest('hex');
const under = (name, roots) => roots.some(root => name.startsWith(root + '/'));
const decode = bytes => new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes);
class Invalid extends Error {}
const check = (v, reason) => { if (!v) throw new Invalid(reason); };

function version(value, control) {
  const match = /^(0|[1-9]\d{0,4})\.(0|[1-9]\d{0,4})\.(0|[1-9]\d{0,4})\+([1-9]\d{0,9})$/.exec(value);
  check(match && match[0] === value, 'version-format');
  const [, major, minor, patch, code] = match.map(Number);
  if (control) check(value === BASE_VERSION, 'control-version');
  else check((major > 0 || minor > 1 || (minor === 1 && patch > 3)) &&
    code > 4 && code <= 2100000000, 'version-not-newer');
}

export function options(args) {
  const [mode, ...pairs] = args;
  check(['control', 'candidate'].includes(mode), 'mode');
  const control = mode === 'control';
  const required = control ? ['repo', 'source'] :
    ['repo', 'source', 'commit', 'ui', 'workspace', 'version'];
  const result = { control };
  for (let i = 0; i < pairs.length; i += 2) {
    const flag = pairs[i], key = flag.slice(2), value = pairs[i + 1];
    check(flag.startsWith('--') && required.includes(key) && !Object.hasOwn(result, key) &&
      value && !value.startsWith('--') && !value.includes('\0'), 'option');
    result[key] = value;
  }
  check(required.every(k => Object.hasOwn(result, k)), 'missing-option');
  if (control) Object.assign(result, { commit: BASE, version: BASE_VERSION });
  else {
    const commits = [result.commit, result.ui, result.workspace];
    check(commits.every(id => OID.test(id) && id.length === 40 && !/^0+$/.test(id)), 'commit-format');
    check(new Set([BASE, ...commits]).size === 4, 'distinct-reviews');
  }
  version(result.version, control);
  if (!control) check(Object.entries(REVIEW).every(([key, value]) => result[key] === value), 'not-reviewed-candidate');
  return result;
}

function localGit(repo, ...args) {
  // Never invoke a shell or request missing objects from a partial clone.
  // Unknown flags, unavailable objects and older Git versions fail closed.
  try {
    return execFileSync('git', [
      '--no-optional-locks', '--no-lazy-fetch', '--no-replace-objects',
      '-c', 'protocol.allow=never', '-c', 'core.hooksPath=/dev/null',
      '-c', 'core.fsmonitor=false', '-C', repo, ...args,
    ], {
      env: {
        PATH: process.env.PATH, LC_ALL: 'C', GIT_ALLOW_PROTOCOL: 'none',
        GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_NOSYSTEM: '1',
        GIT_NO_LAZY_FETCH: '1', GIT_NO_REPLACE_OBJECTS: '1',
        GIT_OPTIONAL_LOCKS: '0', GIT_TERMINAL_PROMPT: '0',
      },
      timeout: 15000, maxBuffer: MAX_TREE, stdio: ['ignore', 'pipe', 'pipe'],
    });
  } catch { throw new Invalid('local-git-unavailable'); }
}

function tree(repo, id, roots) {
  check(localGit(repo, 'cat-file', '-t', id).equals(Buffer.from('commit\n')), 'not-commit');
  const raw = localGit(repo, 'ls-tree', '-rz', '--full-tree', id, '--', ...roots);
  if (id === BASE) check(hash(raw) === BASE_TREE, 'baseline-tree');
  if (id === REVIEW.commit) check(hash(raw) === CANDIDATE_TREE, 'candidate-tree');
  return parseTree(raw, roots);
}

export function parseTree(raw, roots = ROOTS) {
  check(raw.length > 0 && raw.length <= MAX_TREE && raw.at(-1) === 0, 'tree-framing');
  const rows = decode(raw).slice(0, -1).split('\0');
  check(rows.length <= MAX_FILES, 'tree-size');
  const files = new Map();
  const folded = new Set();
  for (const row of rows) {
    const m = /^(100644|100755) blob ([a-f0-9]{40})\t([A-Za-z0-9_./-]+)$/.exec(row);
    check(m && m[0] === row, 'tree-kind-or-name');
    const [, mode, oid, name] = m;
    const parts = name.split('/');
    check(name.length <= 512 && parts.length <= 32 && under(name, roots) && parts.every(
      p => p.length && (p === '.gitignore' || !p.startsWith('.')) && !p.endsWith('.') &&
        !['build', 'target', 'local.properties', 'key.properties', 'jniLibs'].includes(p)),
    'source-path');
    check(!/\.(apk|aab|so|keystore|jks|p12|key|pem)$/i.test(name), 'staged-or-secret');
    const lower = name.toLowerCase();
    check(!folded.has(lower), 'duplicate-path');
    folded.add(lower);
    files.set(name, { mode, oid });
  }
  for (const name of folded) {
    for (let i = name.indexOf('/'); i >= 0; i = name.indexOf('/', i + 1))
      check(!folded.has(name.slice(0, i)), 'file-as-directory');
  }
  for (const root of roots)
    check([...files.keys()].some(name => name.startsWith(root + '/')), 'missing-root');
  return files;
}

const same = (a, b) => a?.mode === b?.mode && a?.oid === b?.oid;
const names = (...maps) => [...new Set(maps.flatMap(m => [...m.keys()]))].sort();

function exactReview(candidate, approved, roots, reason) {
  for (const name of names(candidate, approved)) {
    if (under(name, roots)) check(same(candidate.get(name), approved.get(name)), reason);
  }
}

export function composition(base, candidate, ui, workspace) {
  // Review source *and* tests. Matching one sentinel would not detect a partial merge.
  exactReview(candidate, ui, [UI], 'ui-review-drift');
  exactReview(candidate, workspace, APP_FEATURE, 'workspace-review-drift');
  const changes = { ui: [], workspace: [], notes: [] };
  for (const name of names(base, candidate)) {
    const from = base.get(name), to = candidate.get(name);
    if (same(from, to)) continue;
    check(to && to.mode === '100644', 'removed-or-executable');
    if (name === PUBSPEC) continue;
    if (name.startsWith(UI + '/') && name !== UI + '/pubspec.yaml') changes.ui.push(name);
    else if (under(name, APP_FEATURE) && name.endsWith('.dart')) changes.workspace.push(name);
    else if (/^tablet_app\/[A-Za-z0-9_.-]+\.md$/.test(name)) changes.notes.push(name);
    else throw new Invalid('protected-source-change');
  }
  for (const path of ['lib/src/ide_shell.dart', 'lib/src/save_prompt.dart', 'test/save_review_test.dart'])
    check(changes.ui.includes(UI + '/' + path), 'missing-close-review');
  for (const path of ['lib/fixture_evidence.dart', 'lib/main.dart', 'test/fixture_evidence_widget_test.dart'])
    check(changes.workspace.includes(APP + '/' + path), 'missing-example-change-or-tests');
  check(candidate.get(PUBSPEC)?.mode === '100644' &&
    !same(base.get(PUBSPEC), candidate.get(PUBSPEC)), 'unchanged-version');
  return changes;
}

function readOne(path, mode, remaining) {
  const before = lstatSync(path);
  check(before.isFile() && before.nlink === 1, 'not-private-file');
  check(Boolean(before.mode & 0o100) === (mode === '100755') &&
    (mode === '100755' || !(before.mode & 0o111)), 'execution-mode');
  check(before.size <= MAX_FILE && before.size <= remaining, 'input-size');
  const fd = openSync(path, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  try {
    const opened = fstatSync(fd);
    check(opened.isFile() && opened.nlink === 1 && opened.ino === before.ino &&
      opened.dev === before.dev && opened.size === before.size, 'input-replaced');
    const bytes = readFileSync(fd);
    const end = fstatSync(fd);
    check(bytes.length === opened.size && end.size === opened.size && end.ctimeMs === opened.ctimeMs &&
      end.mtimeMs === opened.mtimeMs && end.nlink === 1, 'input-changed');
    return bytes;
  } finally { closeSync(fd); }
}

export function checkPubspec(bytes, expected) {
  const text = decode(bytes);
  const line = 'version: ' + expected;
  check(text.split('\n').filter(v => v === line).length === 1 &&
    hash(text.replace(line, 'version: ' + BASE_VERSION)) === BASE_PUBSPEC,
  'pubspec-version-or-dependencies');
}

// Accept only an isolated export, not the checkout, a populated AOT workspace
// or a previous Gradle build directory. Stop at unexpected names without opening them.
export function inspectSource(source, files, expectedVersion) {
  const root = resolve(source);
  check(realpathSync(root) === root && lstatSync(root).isDirectory(), 'source-root');
  const directories = new Map();
  for (const name of files.keys()) {
    let parent = '';
    for (const part of name.split('/')) {
      if (!directories.has(parent)) directories.set(parent, new Set());
      directories.get(parent).add(part);
      parent = parent ? parent + '/' + part : part;
    }
  }
  for (const [name, allowed] of directories) {
    const dir = join(root, name);
    check(lstatSync(dir).isDirectory() && realpathSync(dir) === dir, 'linked-directory');
    const entries = readdirSync(dir);
    check(entries.length === allowed.size && entries.every(key => allowed.has(key)), 'dirty-source');
  }
  const lines = [], uiLines = [], counts = Object.fromEntries(ROOTS.map(k => [k, 0]));
  let size = 0;
  for (const name of names(files)) {
    const expected = files.get(name);
    const bytes = readOne(join(root, name), expected.mode, MAX_TOTAL - size);
    size += bytes.length;
    check(gitBlob(bytes) === expected.oid, 'git-blob');
    if (name === PUBSPEC) checkPubspec(bytes, expectedVersion);
    const rootName = ROOTS.find(key => name.startsWith(key + '/'));
    counts[rootName]++;
    const sha = hash(bytes);
    lines.push(sha + '  ' + name + '\n');
    if (rootName === UI) uiLines.push(sha + '  ./' + name.slice(UI.length + 1) + '\n');
  }
  return { counts, bytes: size, sourceSha256: hash(lines.join('')), uiSha256: hash(uiLines.join('')) };
}

export function checkInputs(args) {
  const opt = options(args);
  const repo = resolve(opt.repo);
  check(lstatSync(repo).isDirectory() && realpathSync(repo) === repo, 'repository-root');
  const baseline = tree(repo, BASE, ROOTS);
  const candidate = opt.control ? baseline : tree(repo, opt.commit, ROOTS);
  const changes = opt.control ? null : composition(
    baseline, candidate, tree(repo, opt.ui, [UI]), tree(repo, opt.workspace, APP_FEATURE));
  const checked = inspectSource(opt.source, candidate, opt.version);
  if (opt.control) check(checked.sourceSha256 === BASE_LEDGER, 'baseline-source');
  else {
    check(checked.counts[UI] === 57 && checked.uiSha256 === UI13_LEDGER, 'not-frozen-ui13');
    check(checked.sourceSha256 === CANDIDATE_LEDGER, 'candidate-source');
  }
  return {
    status: opt.control ? 'control-rehearsal-only' : 'candidate-source-consistent',
    commit: opt.commit, version: opt.version, ui: opt.ui ?? null, workspace: opt.workspace ?? null,
    files: candidate.size, ...checked, changes,
    testsExecuted: false, apkBuilt: false, deviceVerified: false,
  };
}

export function run(args) {
  try {
    const result = checkInputs(args);
    return { code: result.status === 'control-rehearsal-only' ? 2 : 0, result };
  } catch (e) {
    return { code: 1, result: { status: 'blocked', reason: e instanceof Invalid ? e.message : 'unreadable-input' } };
  }
}

if (import.meta.main ?? (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url)) {
  const { result, code } = run(process.argv.slice(2));
  console.log(JSON.stringify(result));
  process.exitCode = code;
}
