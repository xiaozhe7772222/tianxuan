// Offline synthetic fixtures. These ZIP/ELF files are NOT installable Android builds.
import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmdirSync, symlinkSync, unlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { crc32, deflateRawSync } from 'node:zlib';
import { inspectElf, verifyArchive } from './verify_native_apk.mjs';

const folder = mkdtempSync(join(tmpdir(), 'tx-native-test-'));
const created = [];
after(() => { for (const path of created) unlinkSync(path); rmdirSync(folder); });
const script = fileURLToPath(new URL('./verify_native_apk.mjs', import.meta.url));
const run = (...args) => spawnSync(process.execPath, [script, ...args], { encoding: 'utf8' });
const lib = 'lib/arm64-v8a/';
const name = 'libcore.so';
const arm = { profile: 'arm64' };
const u64 = (buf, i, n) => buf.writeBigUInt64LE(BigInt(n), i);

function segment(buf, index, type, off, addr, bytes, align) {
  const p = 64 + 56 * index;
  buf.writeUInt16LE(index + 1, 56);
  buf.writeUInt32LE(type, p);
  buf.writeUInt32LE(5, p + 4);
  u64(buf, p + 8, off); u64(buf, p + 16, addr);
  u64(buf, p + 32, bytes); u64(buf, p + 40, bytes); u64(buf, p + 48, align);
}

function elf(align = 16384, type = 3) {
  const buf = Buffer.alloc(512);
  buf.set([0x7f, 69, 76, 70, 2, 1, 1]);
  buf.writeUInt16LE(type, 16);
  buf.writeUInt16LE(183, 18);
  buf.writeUInt32LE(1, 20);
  u64(buf, 32, 64);
  buf.writeUInt16LE(64, 52);
  buf.writeUInt16LE(56, 54);
  segment(buf, 0, 1, 0, 0, buf.length, align);
  return buf;
}

function dynamicElf(needed) {
  const b = elf();
  segment(b, 1, 2, 192, 192, 64, 8);
  u64(b, 192, 1); u64(b, 200, 1); // DT_NEEDED
  u64(b, 208, 5); u64(b, 216, 384); // DT_STRTAB
  u64(b, 224, 10); u64(b, 232, needed.length + 2); // DT_STRSZ
  b.write(needed, 385);
  return b;
}

function save(data) {
  const file = join(folder, 'sample-' + created.length + '.zip');
  writeFileSync(file, data);
  created.push(file);
  return file;
}

// Write classic ZIP structures including optional bit-3 descriptors, deflate and local padding.
function zip(rows, { align = false, comment = '', gap = 0 } = {}) {
  const parts = [], index = [];
  let cursor = 0;
  for (const [filename, data, method = 0, flags = 0] of rows) {
    const raw = method === 8 ? deflateRawSync(data) : data;
    const entry = Buffer.from(filename);
    const pad = align ? (16384 - (cursor + 30 + entry.length) % 16384) % 16384 : 0;
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(flags, 6);
    local.writeUInt16LE(method, 8);
    const sizes = Buffer.alloc(12);
    sizes.writeUInt32LE(crc32(data), 0);
    sizes.writeUInt32LE(raw.length, 4);
    sizes.writeUInt32LE(data.length, 8);
    const descriptor = flags & 8 ? sizes : Buffer.alloc(0);
    if (!(flags & 8)) sizes.copy(local, 14);
    local.writeUInt16LE(entry.length, 26);
    local.writeUInt16LE(pad, 28);
    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50);
    central.writeUInt16LE(20, 4);
    local.copy(central, 6, 4, 14);
    sizes.copy(central, 16);
    central.writeUInt16LE(entry.length, 28);
    central.writeUInt32LE(cursor, 42);
    parts.push(local, entry, Buffer.alloc(pad), raw, descriptor);
    index.push(central, entry);
    cursor += 30 + entry.length + pad + raw.length + descriptor.length;
  }
  const dir = Buffer.concat(index);
  const tail = Buffer.alloc(22);
  tail.writeUInt32LE(0x06054b50);
  tail.writeUInt16LE(rows.length, 8);
  tail.writeUInt16LE(rows.length, 10);
  tail.writeUInt32LE(dir.length, 12);
  tail.writeUInt32LE(cursor + gap, 16);
  tail.writeUInt16LE(Buffer.byteLength(comment), 20);
  return Buffer.concat([...parts, Buffer.alloc(gap), dir, tail, Buffer.from(comment)]);
}

function audit(rows, opts = arm) {
  return verifyArchive(save(zip(rows)), opts);
}

test('baseline: all six required payloads, exec loader, signed-APK style gap, deflate and descriptor', () => {
  const rows = ['libandroid-shmem.so', 'libproot.so', 'libproot-loader.so',
    'libpty_native.so', 'libtalloc.so', 'libtermux.so'].map(n =>
    [lib + n, elf(16384, n === 'libproot-loader.so' ? 2 : 3), 8, 8]);
  rows.push(['assets/bin/guest.so', Buffer.from('guest asset, not a host library')]);
  const path = save(zip(rows, { comment: 'apk-comment', gap: 1024 }));
  const original = readFileSync(path);
  const result = verifyArchive(path);
  assert.deepEqual(result.issues, []);
  assert.equal(result.files.length, 6);
  assert.equal(result.files[2].type, 'ET_EXEC');
  assert.deepEqual(result.files[0].alignments, [16384]);
  assert.match(result.files[0].sha256, /^[a-f0-9]{64}$/);
  assert.deepEqual(readFileSync(path), original);
});

test('baseline and replacement profiles fail on required payload omissions', () => {
  const rows = [[lib + name, elf()]];
  assert.equal(audit(rows, {}).issues.length, 6);
  const result = audit(rows, { ...arm, required: [name, 'libflutter.so', 'libapp.so'] });
  assert.deepEqual(result.issues, ['missing required entry ' + lib + 'libflutter.so',
    'missing required entry ' + lib + 'libapp.so']);
});

test('4 KiB dependency in AAR is reported; filtered foreign ABI does not count', () => {
  const rows = [['jni/arm64-v8a/libtermux.so', elf(4096)], ['jni/x86/libtermux.so', Buffer.alloc(1)]];
  const result = audit(rows, { profile: 'aar' });
  assert.equal(result.files.length, 1);
  assert.equal(result.issues.length, 1);
  assert.match(result.issues[0], /libtermux\.so: PT_LOAD #0: p_align=4096/);
  assert.equal(audit(rows.slice(1), { profile: 'aar' }).ok, false);
});

test('checks every library and every PT_LOAD, not just the first', () => {
  const bad = elf();
  segment(bad, 1, 1, 384, 384, 40, 4096);
  const result = audit([[lib + name, elf(65536)], [lib + 'libnested.so', bad]]);
  assert.deepEqual(result.files[1].alignments, [16384, 4096]);
  assert.match(result.issues[0], /libnested\.so: PT_LOAD #1/);
});

test('unaligned, non-power-of-two and incongruent mappings fail', () => {
  for (const n of [0, 1, 8192, 24576]) assert.equal(inspectElf(name, elf(n)).issues.length, 1);
  const b = elf();
  u64(b, 80, 4096);
  assert.match(inspectElf(name, b).issues[0], /congruent/);
  u64(b, 80, 1n << 54n);
  assert.deepEqual(inspectElf(name, b).issues, []);
});

test('malformed ELF headers, wrong architecture/class/endianness, non-PIE JNI and bounds fail', () => {
  for (const [pos, value] of [[0, 0], [4, 1], [5, 2], [6, 0], [16, 2], [18, 62],
    [20, 0], [52, 0], [54, 0], [56, 0], [64, 0]]) {
    const b = elf();
    b[pos] = value;
    assert.throws(() => inspectElf(name, b));
  }
  for (const pos of [32, 72, 96]) {
    const b = elf();
    u64(b, pos, 1n << 60n);
    assert.throws(() => inspectElf(name, b));
  }
  const shortMem = elf();
  u64(shortMem, 104, 5);
  assert.throws(() => inspectElf(name, shortMem), /memory size/);
  assert.throws(() => inspectElf(name, Buffer.alloc(16)), /truncated/);
});

test('Bionic checks use PT_DYNAMIC and PT_INTERP, not stray debug strings', () => {
  const b = dynamicElf('libc.so');
  b.write('libc.so.6', 430);
  assert.deepEqual(inspectElf(name, b).issues, []);
  assert.deepEqual(inspectElf(name, b).needed, ['libc.so']);
  assert.match(inspectElf(name, dynamicElf('libc.so.6')).issues[0], /Android\/Bionic/);
  const exe = elf();
  segment(exe, 1, 3, 400, 400, 40, 1);
  exe.write('/lib/ld-linux-aarch64.so.1', 400);
  assert.match(inspectElf(name, exe).issues[0], /PT_INTERP/);
});

test('invalid dynamic tables fail before accepting dependencies', () => {
  for (const [at, value] of [[200, 9999], [216, 9999], [232, 0], [240, 2]]) {
    const b = dynamicElf('libc.so');
    u64(b, at, value);
    assert.throws(() => inspectElf(name, b));
  }
});

test('empty, duplicate, malformed, mixed-ABI and encrypted archives fail', () => {
  const row = [lib + name, elf()];
  assert.equal(audit([]).ok, false);
  assert.match(audit([row, row]).issues[0], /duplicate/);
  assert.match(audit([row, [lib + '../bad.so', elf()]]).issues[0], /invalid native/);
  assert.match(audit([row, ['lib/x86_64/libextra.so', elf()]]).issues[0], /unexpected ABI/);
  assert.match(audit([[lib + name, elf(), 0, 1]]).issues[0], /encrypted/);
});

test('direct ZIP mapping is distinct from ELF alignment and legacy extraction', () => {
  const opts = { ...arm, directZip: true };
  const rows = [[lib + name, elf()]];
  assert.equal(audit(rows).ok, true);
  assert.equal(audit(rows, opts).ok, false);
  assert.equal(verifyArchive(save(zip(rows, { align: true })), opts).ok, true);
  assert.equal(verifyArchive(save(zip([[lib + name, elf(), 8]], { align: true })), opts).ok, false);
});

test('bad CRC, mismatched local name, ZIP64 and broken directory are rejected', () => {
  const one = () => zip([[lib + name, elf()]]);
  const corrupt = one();
  corrupt[30 + (lib + name).length + 300] ^= 1;
  assert.match(verifyArchive(save(corrupt), arm).issues[0], /CRC-32/);
  const other = one();
  other[30] ^= 1;
  assert.match(verifyArchive(save(other), arm).issues[0], /name mismatch/);
  const zip64 = one();
  zip64.writeUInt16LE(0xffff, zip64.length - 12);
  assert.throws(() => verifyArchive(save(zip64), arm), /ZIP64/);
  assert.throws(() => verifyArchive(save(one().subarray(0, 20)), arm), /central-directory/);
});

test('CLI: JSON success, gate failure, malformed input and usage errors use codes 0, 1, 2', () => {
  const path = save(zip([[lib + name, elf()]]));
  const good = run('--profile', 'arm64', '--require', name, '--json', path);
  assert.equal(good.status, 0);
  assert.equal(JSON.parse(good.stdout).ok, true);
  const missing = run('--json', path);
  assert.equal(missing.status, 1);
  assert.equal(JSON.parse(missing.stdout).ok, false);
  const bad = run('--json', save(Buffer.from('not a ZIP')));
  assert.equal(bad.status, 2);
  assert.match(JSON.parse(bad.stdout).issues[0], /central-directory/);
  assert.equal(run('--require', '../bad.so', path).status, 2);
  assert.equal(run('--profile', 'aar', '--direct-zip', path).status, 2);
});

test('CLI cannot silently skip checks when launched through a symlink', { skip: process.platform === 'win32' }, () => {
  const link = join(folder, 'checker-link.mjs');
  symlinkSync(script, link);
  created.push(link);
  const result = spawnSync(process.execPath, [link, '--json', save(zip([]))], { encoding: 'utf8' });
  assert.equal(result.status, 1);
  assert.equal(JSON.parse(result.stdout).ok, false);
});
