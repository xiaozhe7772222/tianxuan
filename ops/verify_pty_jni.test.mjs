// Synthetic structural fixtures only: neither DEX nor ELF contains executable code.
import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, rmdirSync, unlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { crc32 } from 'node:zlib';
import { dexDefinitions, jniExports, verifyPtyJni } from './verify_pty_jni.mjs';

const dir = mkdtempSync(join(tmpdir(), 'tx-pty-gate-'));
const created = [];
after(() => { for (const file of created) unlinkSync(file); rmdirSync(dir); });
const cli = fileURLToPath(new URL('./verify_pty_jni.mjs', import.meta.url));
const lib = 'lib/arm64-v8a/libpty_native.so';
const names = ['closeFd', 'killPid', 'openAndExec', 'readFd', 'resizeFd', 'waitPid', 'writeFd'];
const symbols = names.map(n => 'Java_top_wkbin_tianxuan_runtime_pty_NativePty_' + n);
const nativeClass = 'Ltop/wkbin/tianxuan/runtime/pty/NativePty;';
const as64 = (b, p, x) => b.writeBigUInt64LE(BigInt(x), p);

function dex({ owner = nativeClass, referenceOnly = false, flags = 0x111, wrongArg = false } = {}) {
  const b = Buffer.alloc(2048);
  b.write('dex\n039\0');
  b.writeUInt32LE(b.length, 32);
  b.writeUInt32LE(112, 36);
  b.writeUInt32LE(0x12345678, 40);
  const types = [owner, 'V', 'I', '[I', '[B', '[Ljava/lang/String;', 'Ljava/lang/String;'];
  const strings = [...types, ...names];
  const proto = [
    [1, [2]], [2, [2, 2]], [3, [5, 5, 6, 2, 2]], [2, [2, wrongArg ? 2 : 4]],
    [2, [2, 2, 2]], [1, [2]], [2, [2, 4, 2, 2]],
  ];
  const tables = [[strings.length, 112], [types.length, 200], [proto.length, 256],
    [0, 0], [names.length, 400], [referenceOnly ? 0 : 1, 512]];
  tables.flat().forEach((v, i) => b.writeUInt32LE(v, 56 + 4 * i));
  let off = 1024;
  strings.forEach((s, i) => {
    b.writeUInt32LE(off, 112 + 4 * i); b[off++] = s.length;
    off += b.write(s, off) + 1;
  });
  types.forEach((_, i) => b.writeUInt32LE(i, 200 + 4 * i));
  proto.forEach(([ret, params], i) => {
    b.writeUInt32LE(ret, 256 + 12 * i + 4);
    b.writeUInt32LE(600 + 16 * i, 256 + 12 * i + 8);
    b.writeUInt32LE(params.length, 600 + 16 * i);
    params.forEach((t, j) => b.writeUInt16LE(t, 604 + 16 * i + 2 * j));
    b.writeUInt16LE(i, 400 + 8 * i + 2);
    b.writeUInt32LE(types.length + i, 400 + 8 * i + 4);
  });
  b.writeUInt32LE(800, 512 + 24);
  b.set([0, 0, 0, names.length], 800);
  names.forEach((_, i) => {
    const f = i === 0 ? flags : 0x111;
    b.set([i === 0 ? 0 : 1, (f & 127) | 128, f >>> 7, 0], 804 + i * 4);
  });
  return b;
}

function elf(exports = symbols) {
  const b = Buffer.alloc(2048);
  b.set([0x7f, 69, 76, 70, 2, 1, 1]);
  b.writeUInt16LE(3, 16); b.writeUInt16LE(183, 18); b.writeUInt32LE(1, 20);
  as64(b, 32, 64); as64(b, 40, 1536);
  [64, 56, 1, 64, 4].forEach((v, i) => b.writeUInt16LE(v, 52 + 2 * i));
  b.writeUInt32LE(1, 64); b.writeUInt32LE(5, 68);
  as64(b, 96, b.length); as64(b, 104, b.length); as64(b, 112, 16384);
  const code = 1600, str = 1664, dyn = 1728;
  b.writeUInt32LE(1, code + 4); as64(b, code + 8, 6); as64(b, code + 16, 256);
  as64(b, code + 24, 256); as64(b, code + 32, 128);
  b.writeUInt32LE(3, str + 4); as64(b, str + 24, 768); as64(b, str + 32, 768);
  b.writeUInt32LE(11, dyn + 4); as64(b, dyn + 24, 384); as64(b, dyn + 32, 24 * (exports.length + 1));
  b.writeUInt32LE(2, dyn + 40); as64(b, dyn + 56, 24);
  let cursor = 769;
  exports.forEach((name, i) => {
    const pos = 408 + 24 * i;
    b.writeUInt32LE(cursor - 768, pos); b[pos + 4] = 0x12;
    b.writeUInt16LE(1, pos + 6); as64(b, pos + 8, 256 + i);
    cursor += b.write(name, cursor) + 1;
  });
  return b;
}

function apk(rows) {
  let offset = 0;
  const parts = [], index = [];
  for (const [path, bytes] of rows) {
    const local = Buffer.alloc(30), central = Buffer.alloc(46), name = Buffer.from(path);
    local.writeUInt32LE(0x04034b50);
    local.writeUInt32LE(crc32(bytes), 14);
    local.writeUInt32LE(bytes.length, 18); local.writeUInt32LE(bytes.length, 22);
    local.writeUInt16LE(name.length, 26);
    central.writeUInt32LE(0x02014b50);
    local.copy(central, 6, 4, 28);
    central.writeUInt32LE(offset, 42);
    parts.push(local, name, bytes); index.push(central, name);
    offset += 30 + name.length + bytes.length;
  }
  const directory = Buffer.concat(index);
  const tail = Buffer.alloc(22);
  tail.writeUInt32LE(0x06054b50);
  tail.writeUInt16LE(rows.length, 8); tail.writeUInt16LE(rows.length, 10);
  tail.writeUInt32LE(directory.length, 12); tail.writeUInt32LE(offset, 16);
  const path = join(dir, 'fixture-' + created.length + '.apk');
  writeFileSync(path, Buffer.concat([...parts, directory, tail]));
  created.push(path);
  return path;
}

test('all seven instance methods and executable exports match; references do not define a class', () => {
  const path = apk([['classes.dex', dex({ referenceOnly: true })], ['classes6.dex', dex()], [lib, elf()]]);
  const original = readFileSync(path);
  const result = verifyPtyJni(path, createHash('sha256').update(original).digest('hex'));
  assert.deepEqual(result.issues, []);
  assert.equal(result.checks.length, 7);
  assert.deepEqual(result.definitions.map(d => d.dex), ['classes6.dex']);
  assert.ok(result.checks.every(x => x.declared && x.exported));
  assert.deepEqual(readFileSync(path), original);
});

test('the release-style old package cannot satisfy even one current named export', () => {
  const legacy = symbols.map(s => s.replace('tianxuan', 'taixu'));
  const path = apk([['classes.dex', dex()], [lib, elf(legacy)]]);
  const report = verifyPtyJni(path);
  assert.equal(report.issues.length, 7);
  assert.ok(report.checks.every(x => x.declared && !x.exported));
  assert.deepEqual(report.exports, legacy);
});

test('wrong class, signature, static or non-native method and duplicate definitions all fail', () => {
  for (const options of [{ owner: nativeClass.replace('tianxuan', 'taixu') },
    { wrongArg: true }, { flags: 0x119 }, { flags: 0x11 }]) {
    assert.equal(verifyPtyJni(apk([['classes.dex', dex(options)], [lib, elf()]])).ok, false);
  }
  const dup = verifyPtyJni(apk([['classes.dex', dex()], ['classes2.dex', dex()], [lib, elf()]]));
  assert.match(dup.issues[0], /expected one/);
});

test('local, undefined, non-function, hidden and non-executable symbols do not qualify', () => {
  for (const [pos, value] of [[412, 2], [414, 0], [412, 0x11], [413, 2], [1608, 2]]) {
    const b = elf(); b[pos] = value;
    assert.ok(!jniExports(b).includes(symbols[0]));
  }
  const debug = elf();
  debug.writeUInt32LE(2, 1732);
  assert.throws(() => jniExports(debug), /SHT_DYNSYM/);
});

test('JNI_OnLoad is recorded but does not prove any dynamic registration', () => {
  const path = apk([['classes.dex', dex()], [lib, elf(['JNI_OnLoad'])]]);
  const result = verifyPtyJni(path);
  assert.deepEqual(result.exports, ['JNI_OnLoad']);
  assert.equal(result.issues.length, 7);
});

test('reject duplicate archive entries, missing inputs, and malformed DEX/ELF tables', () => {
  assert.throws(() => verifyPtyJni(apk([['classes.dex', dex()], ['classes.dex', dex()]])), /duplicate/);
  assert.throws(() => verifyPtyJni(apk([[lib, elf()], [lib, elf()]])), /duplicate/);
  assert.equal(verifyPtyJni(apk([])).ok, false);
  const bad = dex(); bad.writeUInt32LE(0xffffffff, 100);
  assert.throws(() => dexDefinitions(bad), /outside/);
  const leb = dex(); leb.fill(0xff, 800, 805);
  assert.throws(() => dexDefinitions(leb), /ULEB/);
  const badElf = elf(); badElf.writeUInt32LE(3000, 40);
  assert.throws(() => jniExports(badElf), /outside/);
});

test('CLI JSON exit statuses distinguish pass, digest mismatch and unreadable input', () => {
  const run = (...args) => spawnSync(process.execPath, [cli, '--json', ...args], { encoding: 'utf8' });
  const path = apk([['classes.dex', dex()], [lib, elf()]]);
  const pass = run(path);
  assert.equal(pass.status, 0);
  assert.equal(JSON.parse(pass.stdout).ok, true);
  const mismatch = run('--sha256', '0'.repeat(64), path);
  assert.equal(mismatch.status, 1);
  assert.deepEqual(JSON.parse(mismatch.stdout).issues, ['APK SHA-256 mismatch']);
  assert.equal(run('--sha256', 'bad', path).status, 2);
  assert.equal(run(join(dir, 'missing.apk')).status, 2);
});
