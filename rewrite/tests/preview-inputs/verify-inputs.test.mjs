import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import {
  chmodSync, linkSync, mkdirSync, mkdtempSync, readFileSync, renameSync,
  rmSync, symlinkSync, truncateSync, writeFileSync,
} from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { BASE, REVIEW, options, parseTree, composition, inspectSource, checkPubspec, run } from './verify-inputs.mjs';

const UI = 'flutter/tianxuan_flutter_ui';
const pub = 'tablet_app/pubspec.yaml';
const text = [
  'name: tianxuan_rewrite',
  'description: Isolated Android tablet preview for the TianXuan rewrite.',
  'publish_to: none',
  'version: 0.1.4+5',
  'environment:',
  "  sdk: '>=3.14.3 <4.0.0'",
  'dependencies:',
  '  flutter:',
  '    sdk: flutter',
  '  material_ui: 1.13.0',
  '  tianxuan_flutter_ui:',
  '    path: ../flutter/tianxuan_flutter_ui',
  'dev_dependencies:',
  '  flutter_test:',
  '    sdk: flutter',
  '  flutter_lints: ^6.0.0',
  'flutter:',
  '  uses-material-design: true',
  '',
].join('\n');
const baseText = text.replace(REVIEW.version, '0.1.3+4');
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const oid = bytes => createHash('sha1').update('blob ' + Buffer.byteLength(bytes) + '\0').update(bytes).digest('hex');
const ref = (data, mode = '100644') => ({ mode, oid: oid(data) });
const opts = ['--repo', 'local-repository', '--source', 'private-export'];
const pins = Object.entries(REVIEW).flatMap(([key, value]) => ['--' + key, value]);
const candidate = ['candidate', ...opts, ...pins];
const cliFail = args => assert.equal(run(args).code, 1);

test('mode, local paths and three independently pinned commit identities are required', () => {
  const control = options(['control', ...opts]);
  assert.equal(control.commit, BASE);
  assert.equal(control.version, '0.1.3+4');
  assert.equal(control.control, true);
  const actual = options(candidate);
  assert.equal(actual.control, false);
  for (const [k, v] of Object.entries(REVIEW)) assert.equal(actual[k], v);
  for (let i = 1; i < candidate.length; i += 2) {
    const copy = [...candidate];
    copy.splice(i, 2);
    cliFail(copy);
    cliFail([...candidate, candidate[i], candidate[i + 1]]);
  }
  for (const bad of [[], ['control', ...opts, ...pins], ['candidate', ...opts],
    [...candidate, '--remote', 'x'], [...candidate, '--force'], ['control', ...opts, '--repo']]) cliFail(bad);
});

test('short refs, other commits, switched reviews and version substitutions are rejected before local Git', () => {
  for (const key of ['commit', 'ui', 'workspace']) {
    for (const value of [BASE, REVIEW.ui === REVIEW[key] ? REVIEW.workspace : REVIEW.ui,
      'main', '11eac7c', '0'.repeat(40), '1'.repeat(40), REVIEW[key].toUpperCase(), REVIEW[key] + '\n']) {
      const changed = [...candidate];
      changed[changed.indexOf('--' + key) + 1] = value;
      assert.throws(() => options(changed));
    }
  }
  for (const version of ['0.1.3+4', '0.1.3+5', '0.1.4+4', '0.1.4+05', '0.1.4+5\n', '0.1.5+6',
    '0.1.4+2100000001', '-1.1.4+5', '0.1.4+5-rc1']) {
    const changed = [...candidate];
    changed[changed.indexOf('--version') + 1] = version;
    assert.throws(() => options(changed));
  }
});

test('app version is the only mutable line of the reviewed pubspec', () => {
  checkPubspec(Buffer.from(baseText), '0.1.3+4');
  checkPubspec(Buffer.from(text), REVIEW.version);
  for (const bad of [baseText, text.replace('1.13.0', '1.13.1'), text.replace('path: ../', 'path: ../../'),
    text + 'version: 0.1.4+5\n', text.replaceAll('\n', '\r\n'), '\uFEFF' + text, text.trimEnd()]) {
    assert.throws(() => checkPubspec(Buffer.from(bad), REVIEW.version));
  }
  const source = readFileSync(new URL('../../build-evidence/ide-preview-5edcdc0/source.sha256', import.meta.url));
  assert.equal(hash(source), '587a78412c594f18910ec2fdab4e4aec170c9f3754bcce46d87b7baea03bdb15');
  assert.ok(source.toString().includes(hash(baseText) + '  ' + pub + '\n'));
});

const line = (name, spec = ref(name)) => spec.mode + ' blob ' + spec.oid + '\t' + name + '\0';
const parse = text => parseTree(Buffer.from(text), ['tablet_app']);

test('only NUL-terminated tracked regular Git blobs in all requested roots are accepted', () => {
  const raw = line(pub);
  assert.equal(parse(raw).size, 1);
  assert.throws(() => parseTree(Buffer.from(raw)));
  for (const data of ['', raw.slice(0, -1), raw + '\0', raw.replace('100644', '120000'),
    raw.replace('100644', '160000'), raw.replace(' blob ', ' tree '), raw.replace(' blob ', ' commit '),
    raw.replace(' blob ', '  blob '), raw.replace('\t', ' '), raw.replace('\t', 'f\t'),
    raw + raw, raw + line(pub.toUpperCase().replace('TABLET_APP', 'tablet_app')),
    raw + line(pub + '/inner'), raw.repeat(4097)]) assert.throws(() => parse(data));
  assert.throws(() => parseTree(Buffer.from([0xff, 0]), ['tablet_app']));
  assert.throws(() => parseTree(Buffer.alloc(4194305)));
});

test('escape, hidden, generated, signing and packaged paths are not valid source inputs', () => {
  for (const name of ['/etc/file', 'other/source.dart', 'tablet_app', 'tablet_app/', 'tablet_app//x',
    ...['.', '..', 'x/../y', '.git/config', '.dart_tool/u', 'android/local.properties',
      'build/app/release', 'key.properties', 'x/debug.keystore', 'priv.PEM', 'a.apk', 'b.aab',
      'libflutter.so', 'signing.p12', 'key.JKS', 'x/.hidden', 'jniLibs/file', 'target/release',
      'x\\y', 'y\n', 'a '.repeat(5), 's'.repeat(513), 'x/'.repeat(35) + 'file'].map(v => 'tablet_app/' + v)]) {
    assert.throws(() => parse(line(name)));
  }
  assert.equal(parse(line('tablet_app/.gitignore')).size, 1);
});

function reviews() {
  const base = new Map([
    [pub, ref(baseText)],
    [UI + '/pubspec.yaml', ref('reviewed package')],
    [UI + '/lib/src/ide_shell.dart', ref('old shell')],
    [UI + '/test/save_prompt_test.dart', ref('retained control')],
    ['tablet_app/lib/main.dart', ref('old app')],
    ['tablet_app/test/widget_test.dart', ref('control')],
    ['tablet_app/diagnostics/fixture_behavior_test.dart', ref('diagnostics')],
    ['tablet_app/android/app/build.gradle.kts', ref('android')],
    ['tablet_app/pubspec.lock', ref('pinned')],
    ['rust/agent-core/Cargo.lock', ref('locked')],
    ['rust/android-bridge/src/lib.rs', ref('bridge')],
  ]);
  const current = new Map([...base,
    [UI + '/lib/src/ide_shell.dart', ref('new shell')],
    [UI + '/lib/src/save_prompt.dart', ref('guard')],
    [UI + '/test/save_review_test.dart', ref('stale prompts')],
    ['tablet_app/lib/main.dart', ref('new app')],
    ['tablet_app/lib/fixture_evidence.dart', ref('observer')],
    ['tablet_app/test/fixture_evidence_widget_test.dart', ref('coverage')],
    ['tablet_app/PREVIEW_0.1.4.zh-CN.md', ref('note')],
    [pub, ref(text)],
  ]);
  const ui = new Map([...current].filter(([n]) => n.startsWith(UI + '/')));
  const workspace = new Map([...current].filter(([n]) => /^tablet_app\/(lib|test|diagnostics)\//.test(n)));
  return [base, current, ui, workspace];
}

test('a complete merge keeps notes separate from both reviewed source and test trees', () => {
  const found = composition(...reviews());
  assert.equal(found.ui.length, 3);
  assert.deepEqual(found.notes, ['tablet_app/PREVIEW_0.1.4.zh-CN.md']);
  assert.deepEqual(found.workspace, [
    'tablet_app/lib/fixture_evidence.dart', 'tablet_app/lib/main.dart',
    'tablet_app/test/fixture_evidence_widget_test.dart',
  ]);
});

test('every reviewed UI, host and test blob must match its independent review, in both directions', () => {
  for (const side of [2, 3]) {
    for (const file of reviews()[side].keys()) {
      for (const i of [1, side]) {
        const data = reviews();
        data[i].delete(file);
        assert.throws(() => composition(...data));
        data[i].set(file, ref('different'));
        assert.throws(() => composition(...data));
      }
    }
  }
});

test('key integration files cannot be omitted even if a second source has the same omission', () => {
  for (const path of [UI + '/lib/src/save_prompt.dart', UI + '/lib/src/ide_shell.dart',
    UI + '/test/save_review_test.dart', 'tablet_app/lib/fixture_evidence.dart',
    'tablet_app/lib/main.dart', 'tablet_app/test/fixture_evidence_widget_test.dart']) {
    const spec = reviews();
    for (const i of [1, path.startsWith(UI) ? 2 : 3]) {
      if (spec[0].has(path)) spec[i].set(path, spec[0].get(path));
      else spec[i].delete(path);
    }
    assert.throws(() => composition(...spec));
  }
});

test('Android inputs, Rust, dependencies, executable flags and lockfiles are protected', () => {
  for (const name of ['rust/android-bridge/src/lib.rs', 'tablet_app/android/app/build.gradle.kts',
    'tablet_app/pubspec.lock', 'rust/agent-core/Cargo.lock', UI + '/pubspec.yaml', 'tablet_app/tool/other.mjs']) {
    const spec = reviews();
    spec[1].set(name, ref('changed'));
    if (name.startsWith(UI)) spec[2].set(name, spec[1].get(name));
    assert.throws(() => composition(...spec));
  }
  const stale = reviews();
  stale[1].set(pub, stale[0].get(pub));
  assert.throws(() => composition(...stale));
  const changed = reviews();
  changed[1].set('tablet_app/PREVIEW_0.1.4.zh-CN.md', ref('note', '100755'));
  assert.throws(() => composition(...changed));
});

// Temporary synthetic data only. No Git command, Flutter, signing file or real project.
function fixture(t) {
  const area = mkdtempSync(join(tmpdir(), 'tx-verify-inputs-'));
  t.after(() => rmSync(area, { force: true, recursive: true }));
  const root = join(area, 'snapshot');
  const contents = new Map([
    [pub, text],
    ['tablet_app/android/gradlew', 'placeholder'],
    [UI + '/lib/src/ide_shell.dart', 'shell'],
    ['rust/agent-core/src/lib.rs', 'core'],
    ['rust/android-bridge/src/lib.rs', 'bridge'],
  ]);
  const tree = [];
  for (const [name, bytes] of contents) {
    const exec = name.endsWith('/gradlew');
    const path = join(root, name);
    tree.push(line(name, ref(bytes, exec ? '100755' : '100644')));
    mkdirSync(join(path, '..'), { recursive: true });
    writeFileSync(path, bytes, { mode: exec ? 0o700 : 0o600 });
  }
  const files = parseTree(Buffer.from(tree.join('')));
  const inspect = () => inspectSource(root, files, REVIEW.version);
  return { area, root, files, inspect, contents };
}

test('per-file Git object identities and sorted SHA-256 ledger cover the whole small export', t => {
  const f = fixture(t);
  const result = f.inspect();
  const lines = [...f.contents.keys()].sort().map(k => hash(f.contents.get(k)) + '  ' + k + '\n');
  assert.equal(result.sourceSha256, hash(lines.join('')));
  assert.equal(result.uiSha256, hash(hash('shell') + '  ./lib/src/ide_shell.dart\n'));
  assert.deepEqual(result.counts, { [UI]: 1, tablet_app: 2, 'rust/agent-core': 1, 'rust/android-bridge': 1 });
  for (const [name, value] of f.contents) {
    const path = join(f.root, name);
    writeFileSync(path, value + '!');
    assert.throws(f.inspect, /git-blob/);
    writeFileSync(path, value);
  }
});

test('extra build outputs, unknown hidden files, empty sibling dirs and missing input are blocked', t => {
  for (const name of ['build', 'tablet_app/android/local.properties', UI + '/.dart_tool',
    'rust/android-bridge/target', '.git', 'empty']) {
    const f = fixture(t);
    if (name === 'empty') mkdirSync(join(f.root, name));
    else writeFileSync(join(f.root, name), 'unknown');
    assert.throws(f.inspect, /dirty-source/);
  }
  const f = fixture(t);
  renameSync(join(f.root, pub), join(f.area, 'missing'));
  assert.throws(f.inspect, /dirty-source/);
});

test('links to identical content and linked parent directories never count as private source files', t => {
  for (const mode of ['symlink', 'hardlink', 'parent', 'root']) {
    const f = fixture(t);
    const name = mode === 'parent' ? join(f.root, 'tablet_app') :
      mode === 'root' ? f.root : join(f.root, pub);
    const other = join(f.area, 'same-content');
    renameSync(name, other);
    if (mode === 'hardlink') linkSync(other, name);
    else symlinkSync(other, name);
    assert.throws(f.inspect);
  }
});

test('mode drift and oversized sparse files fail before accepting a manifest', t => {
  for (const [name, mode] of [['tablet_app/android/gradlew', 0o600], [pub, 0o700]]) {
    const f = fixture(t);
    chmodSync(join(f.root, name), mode);
    assert.throws(f.inspect, /execution-mode/);
  }
  const f = fixture(t);
  truncateSync(join(f.root, pub), 16 * 1024 * 1024 + 1);
  assert.throws(f.inspect, /input-size/);
});

test('blocked checks emit a fixed reason without leaking local path or command error', t => {
  const f = fixture(t);
  const result = run(['control', '--repo', join(f.area, 'not-present'), '--source', f.root]);
  assert.deepEqual(result, { code: 1, result: { status: 'blocked', reason: 'unreadable-input' } });
  assert.equal(JSON.stringify(result).includes(f.area), false);
});
