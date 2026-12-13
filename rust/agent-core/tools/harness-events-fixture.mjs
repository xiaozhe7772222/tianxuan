// Compare declarations and index literal call sites, never execute Kotlin.
// A git archive of the exact baseline is sufficient; no GitHub login needed.
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import assert from 'node:assert/strict';

const root = process.argv[2];
assert(root, 'usage: node tools/harness-events-fixture.mjs PATH_TO_V0_46_0');
const names = [];
function walk(dir) {
  for (const entry of readdirSync(dir, {withFileTypes: true})) {
    if (entry.name === '.git') continue;
    const path = join(dir, entry.name);
    if (entry.isDirectory()) walk(path);
    else if (entry.isFile() && entry.name.endsWith('.kt')) names.push(relative(root, path).split(sep).join('/'));
  }
}
walk(root);
assert.equal(names.length, 1113, 'use a clean tagged source tree, not a workspace with generated files');
const files = new Map();
const fingerprint = createHash('sha256');
for (const path of names.sort()) {
  const data = readFileSync(join(root, path));
  const oid = createHash('sha1').update('blob ' + data.length + '\0').update(data).digest('hex');
  fingerprint.update(path + '\0' + oid + '\n');
  files.set(path, data.toString('utf8'));
}
assert.equal(fingerprint.digest('hex'), '6ecce11934b4fcf10b83daafddb6cc2e8e5eca9e13a5147d388f025939ef1d30',
  'v0.46.0 Kotlin paths or bytes changed; re-audit before updating the fingerprint');

const kt = files.get('harness/src/main/java/top/wkbin/tianxuan/harness/events/HarnessEventBus.kt');
const rust = readFileSync(new URL('../src/event.rs', import.meta.url), 'utf8');
const kotlinClasses = Array.from(kt.matchAll(/data class (\w+)\(([\s\S]*?)\n    \) : HarnessEvent/g));
const envelope = Array.from(rust.split('pub struct Event {')[1].split('\n}')[0]
  .matchAll(/^    pub (\w+): (.+),$/gm), m => [m[1], m[2]]);
assert.deepEqual(envelope.pop(), ['payload', 'Payload']);
const variants = Array.from(rust.split('pub enum Payload {')[1].split('\n}')[0]
  .matchAll(/^    (\w+) \{([\s\S]*?)\n    \},/gm));
assert.equal(kotlinClasses.length, 12);
assert.deepEqual(variants.map(m => m[1]), kotlinClasses.map(m => m[1]));
const rows = [];
for (const [i, match] of kotlinClasses.entries()) {
  const [, kind, body] = match;
  const line = kt.slice(0, match.index).split('\n').length;
  const declarations = body.split('\n').filter(text => text.trim());
  const fields = declarations.map((text, offset) => {
    const [, name, type, nullable, fallback] = text.match(/^\s+(?:override )?val (\w+): (\w+(?:<String>)?)(\??)(?: = (.+))?,$/);
    const base = {String: 'String', Long: 'i64', Int: 'i32', Boolean: 'bool', 'List<String>': 'Vec<String>'}[type];
    assert(base, type);
    const target = name.replace(/[A-Z]/g, ch => '_' + ch.toLowerCase());
    const mapped = nullable ? 'Option<' + base + '>' : base;
    rows.push([kind, line + offset + 1, name, type + nullable, fallback ?? '<required>',
      offset < 2 ? 'Event.' + target : 'Payload::' + kind + '.' + target, mapped]);
    return [target, mapped];
  });
  const inner = Array.from(variants[i][2].matchAll(/^        (\w+): (.+),$/gm), m => [m[1], m[2]]);
  assert.deepEqual([...envelope, ...inner], fields, kind);
}
assert.equal(rows.length, 67);
assert.equal(rows.filter(row => row[4] !== '<required>').length, 8);
const references = [];
for (const [path, text] of files) {
  const scope = path.includes('/src/main/') ? 'main' : 'test-or-other';
  for (const [i, line] of text.split('\n').entries()) {
    const ctor = line.match(/\bHarnessEvent\.(\w+)\(/);
    const check = line.match(/\bis HarnessEvent\.(\w+)/);
    const method = line.match(/\.(logAsked|logDecided)\s*\(|\b(eventBus\.events\.collect)\b/);
    if (ctor) references.push([scope, 'construct', ctor[1], path, i+1]);
    if (check) references.push([scope, 'type-check', check[1], path, i+1]);
    if (method) references.push([scope, 'call', method[1] ?? method[2], path, i+1]);
  }
}
const main = references.filter(row => row[0] === 'main');
assert.equal(main.filter(row => row[1] === 'construct').length, 19);
assert.equal(main.filter(row => row[2] === 'eventBus.events.collect').length, 1);
assert.equal(main.filter(row => row[2] === 'logAsked').length, 1);
assert.equal(main.filter(row => row[2] === 'logDecided').length, 0);
if (process.argv[3] === '--references') {
  console.log('scope\tpattern\tsymbol\tpath\tline');
  for (const row of references) console.log(row.join('\t'));
} else {
  assert.equal(process.argv[3], undefined, 'unexpected argument');
  console.log('event\tline\tfield\tkotlinType\tdefault\trustPath\trustType');
  for (const row of rows) console.log(row.join('\t'));
}
