// Static source ledger, pinned to the exact public 0.46.0 tree.
// It does not execute any Kotlin, Gradle, Python, TypeScript or device tests.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { join } from 'node:path';

const COMMIT = '4fd6a503b33ec1888824957bfdbbd71735716024';
const TREE = '1ec4c5201cabde36703f4a2186d5df461a1b37be';
const SOURCES = '49ab1138debfbb07055153b261f2c457f4d83baf1513064a49c39c429d4254c4';
const lineAt = (text, index) => text.slice(0, index).split('\n').length;
const group = (list, fn) => Object.fromEntries([...new Set(list.map(fn))].sort()
  .map(key => [key, list.filter(e => fn(e) === key).length]));

function requireThat(condition, message) {
  if (!condition) throw Error('Source ledger: ' + message);
}

export function validateTree(tree) {
  requireThat(tree.baselineCommit === COMMIT && tree.gitTree === TREE, 'unexpected baseline');
  requireThat(tree.files?.length === 1860 && tree.fileCount === 1860, 'unexpected path count');
  const digest = createHash('sha256');
  for (const file of tree.files) {
    requireThat(/^[0-9a-f]{40}$/.test(file.oid), 'invalid blob ID');
    digest.update(file.oid + '\t' + file.path + '\n');
  }
  requireThat(digest.digest('hex') === SOURCES, 'ordered source path/hash pairs do not match the pinned tree');
}

function select(path) {
  if (path === 'settings.gradle.kts' || path === 'architecture-policy.json') return 'config';
  if (/\/src\/test\//.test(path)) return 'unit';
  if (/\/src\/androidTest\//.test(path)) return 'device';
  if (/^baselineprofile\/src\/main\/.*\.kt$/.test(path)) return 'profile';
  if (/^ops\/[^/]+_test\.py$/.test(path)) return 'ops';
  if (/^webchat\/tests\/.+\.test\.ts$/.test(path)) return 'web';
  return null;
}

export function extractBlobs(repo, files) {
  const data = execFileSync('git', ['-C', repo, 'cat-file', '--batch'], {
    input: files.map(file => file.oid + '\n').join(''),
    maxBuffer: 32 * 1024 * 1024, env: { ...process.env, GIT_NO_LAZY_FETCH: '1', GIT_NO_REPLACE_OBJECTS: '1' },
  });
  const decoded = new Map();
  let pos = 0;
  for (const { path, oid } of files) {
    const end = data.indexOf(10, pos);
    requireThat(end > pos, 'missing metadata: ' + path);
    const [hash, type, length] = data.toString('ascii', pos, end).split(' ');
    requireThat(type === 'blob' && hash === oid && /^\d+$/.test(length), 'blob unavailable: ' + path);
    const next = end + 1 + Number(length);
    const bytes = data.subarray(end + 1, next);
    const actual = createHash('sha1').update('blob ' + length + '\0').update(bytes).digest('hex');
    requireThat(data[next] === 10 && actual === oid, 'invalid blob: ' + path);
    decoded.set(path, new TextDecoder('utf-8', { fatal: true }).decode(bytes).replaceAll('\r\n', '\n'));
    pos = next + 1;
  }
  requireThat(pos === data.length, 'extra blob output');
  return decoded;
}

function parseConfig(text = '') {
  const config = text.match(/@Config\(([^)]*)\)/)?.[1] ?? '';
  const sdk = config.match(/\bsdk\s*=\s*\[([0-9,\s]+)\]/)?.[1];
  requireThat(!/\bsdk\s*=/.test(config) || sdk, 'unrecognized SDK expression');
  const sdks = sdk?.split(',').map(number => Number(number.trim()));
  requireThat(!sdks || sdks.every(n => Number.isInteger(n) && n > 0), 'invalid SDK number');
  return { sdks, qualifiers: config.match(/\bqualifiers\s*=\s*"([^"]*)"/)?.[1] };
}

// Refuse unsupported source shapes. This is a pinned declaration scanner, not a Kotlin compiler.
export function kotlinCases(source, path) {
  const text = source.replace(/^\uFEFF/, '');
  const packageName = text.match(/^package\s+([\w.]+)/m)?.[1];
  requireThat(packageName, 'package not found: ' + path);
  const tests = [...text.matchAll(/^[ \t]*@Test\b(?:\(([^)]*)\))?\s*((?:@(?:Config|GraphicsMode)\([^)]*\)\s*)*)fun\s+(\x60[^\x60\n]+\x60|[\p{L}\d_]+)\s*\(\s*\)/gmu)];
  const count = [...text.matchAll(/@Test\b/g)].length;
  requireThat(tests.length === count, 'unparsed @Test: ' + path);
  if (!count) return [];
  requireThat(/^import org\.junit\.Test\s*$/m.test(text), 'not a JUnit4 test: ' + path);
  requireThat(!/@Ignore\b|@Parameterized\b/.test(text), 'unexpected ignore/parameterization: ' + path);
  const classes = [...text.matchAll(/^(?:(?:internal|private|public|data|open|abstract)\s+)*class\s+(\w+)/gm)];
  const configCount = [...text.matchAll(/@Config\(/g)].length;
  let assigned = 0;
  for (const cls of classes) {
    const pre = text.slice(0, cls.index);
    const config = pre.match(/@Config\([^)]*\)(?:\s*@\w+\([^)]*\))*\s*$/)?.[0];
    if (config) assigned++;
    cls.config = parseConfig(config);
  }
  const result = [];
  for (const test of tests) {
    const cls = classes.findLast(candidate => candidate.index < test.index);
    requireThat(cls, 'missing test class: ' + path);
    const methodConfig = parseConfig(test[2]);
    if (test[2].includes('@Config(')) assigned++;
    const sdks = methodConfig.sdks ?? cls.config.sdks ?? [null];
    const qualifiers = methodConfig.qualifiers ?? cls.config.qualifiers;
    const method = test[3].replace(/^\x60|\x60$/g, '');
    const name = packageName + '.' + cls[1] + '#' + method;
    const line = lineAt(text, test.index);
    for (const sdk of sdks) {
      result.push({ line, name, sdk, ...(qualifiers ? { qualifiers } : {}),
        ...(test[1] ? { testOptions: test[1].trim() } : {}),
        ...(test[2].includes('@GraphicsMode(') ? { graphicsMode: test[2].match(/@GraphicsMode\(([^)]*)\)/)[1] } : {}) });
    }
  }
  requireThat(assigned === configCount, 'unbound @Config in ' + path);
  return result;
}

function supportingCases(text, path, suite) {
  const matcher = suite === 'ops'
    ? /^[ \t]*def\s+((?:test_|assert_)\w+)\s*\(/gm
    : /^test\("([^"]+)",\s*\(/gm;
  const rows = [...text.matchAll(matcher)].map(m => ({
    line: lineAt(text, m.index), name: m[1],
  }));
  if (path === 'ops/release_guard_test.py') {
    const procedure = text.match(/^def main\(\):/m);
    requireThat(procedure, 'missing release guard main procedure');
    rows.push({ line: lineAt(text, procedure.index), name: 'main', shape: 'procedure' });
  }
  requireThat(rows.length > 0, 'unrecognized support test file: ' + path);
  return rows;
}

function summarize(files, cases, suite) {
  const relevant = cases.filter(row => row.suite === suite);
  return {
    files: files.filter(file => file.suite === suite).length,
    declarations: new Set(relevant.map(row => row.path + ':' + row.line)).size,
    rows: relevant.length,
  };
}

export function ledger(repo, tree) {
  validateTree(tree);
  const included = tree.files.filter(file => select(file.path));
  const sources = extractBlobs(repo, included);
  const settings = sources.get('settings.gradle.kts');
  const gradle = [...settings.matchAll(/^include\("(:[\w:-]+)"\)/gm)].map(m => m[1].slice(1).replaceAll(':', '/'));
  const modules = JSON.parse(sources.get('architecture-policy.json')).modules.map(({ id, path }) => ({ id, path }));
  requireThat(gradle.length === 32 && modules.length === 32 &&
    modules.every(m => gradle.includes(m.path)) && new Set(modules.map(m => m.path)).size === 32,
  'architecture policy and Gradle include list disagree');
  const rows = [], sourcesIndex = [], used = new Set();
  for (const { path, oid } of included) {
    const suite = select(path);
    if (suite === 'config') continue;
    const text = sources.get(path);
    const support = ['ops', 'web'].includes(suite);
    const module = support ? null : modules.find(m => m.path === path.split('/src/')[0])?.id;
    requireThat(support || (module && path.endsWith('.kt')), 'unknown module or language: ' + path);
    const declarations = support ? supportingCases(text, path, suite) : kotlinCases(text, path);
    sourcesIndex.push({ path, oid, module, suite, declarations: new Set(declarations.map(d => d.line)).size,
      rows: declarations.length });
    for (const item of declarations) {
      const row = { module, suite, path, ...item, migration: 'unmapped', execution: 'not-run' };
      const key = [module, suite, support ? path : '', item.name, item.sdk].join('\0');
      requireThat(!used.has(key), 'duplicate test identity: ' + item.name);
      used.add(key);
      rows.push(row);
    }
  }
  const suites = Object.fromEntries(['unit','device','profile','ops','web']
    .map(id => [id, summarize(sourcesIndex, rows, id)]));
  const moduleLedger = modules.map(({ id, path }) => {
    const owned = rows.filter(r => r.module === id);
    const files = sourcesIndex.filter(f => f.module === id);
    return { id, path, unit: summarize(files, owned, 'unit'),
      device: summarize(files, owned, 'device'), profile: summarize(files, owned, 'profile') };
  });
  const index = {
    schema: 1, baselineCommit: COMMIT, gitTree: TREE, execution: 'not-run',
    scope: 'Static declarations only. SDK alternatives expanded from explicit annotations. No executed-case or parity claims.',
    config: included.filter(x => select(x.path) === 'config').map(({ path, oid }) => ({ path, oid })),
    suites, moduleCount: moduleLedger.length,
    unitModuleCount: moduleLedger.filter(m => m.unit.rows > 0).length,
    sdkAlternatives: group(rows.filter(r => r.suite === 'unit'), r => String(r.sdk ?? 'unspecified')),
    modules: moduleLedger, sources: sourcesIndex,
  };
  return { index, rows };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [repo, inventory, output] = process.argv.slice(2);
  if (!repo || !inventory || !output) throw Error('node test-ledger.mjs REPO tracked-paths.json OUTPUT_DIR');
  const { index, rows } = ledger(repo, JSON.parse(readFileSync(inventory, 'utf8')));
  mkdirSync(output, { recursive: true });
  writeFileSync(join(output, 'test-sources.json'), JSON.stringify(index, null, 2) + '\n');
  writeFileSync(join(output, 'test-cases.jsonl'), rows.map(r => JSON.stringify(r)).join('\n') + '\n');
  console.log(JSON.stringify({ moduleCount: index.moduleCount, unitModules: index.unitModuleCount,
    suites: index.suites, sdkAlternatives: index.sdkAlternatives, execution: index.execution }));
}
