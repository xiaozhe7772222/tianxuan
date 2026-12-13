#!/usr/bin/env node
// Read-only TianXuan native-payload gate. No extraction, native execution or network access.
import { closeSync, fstatSync, openSync, readSync, realpathSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { crc32, inflateRawSync } from 'node:zlib';

const ABI = 'arm64-v8a';
const PAGE = 16384;
const BASELINE = [
  'libandroid-shmem.so', 'libproot.so', 'libproot-loader.so',
  'libpty_native.so', 'libtalloc.so', 'libtermux.so',
];
const MAX_MEMBER = 256 * 1024 * 1024;
const MAX_TOTAL = 1024 * 1024 * 1024;
const NAME = /^[a-zA-Z0-9_.+-]+\.so$/;
const check = (ok, message) => { if (!ok) throw new Error(message); };
const u16 = (b, p) => b.readUInt16LE(p);
const u32 = (b, p) => b.readUInt32LE(p);
const u64 = (b, p) => b.readBigUInt64LE(p);

// Standard, single-disk APK/AAR ZIP. Read the tail, directory and selected members only.
// Reject ZIP64 instead of truncating offsets. A signing block before the directory is fine.
function directory(read, size) {
  const tailSize = Math.min(size, 22 + 65535);
  const tail = read(size - tailSize, tailSize);
  let p = tailSize - 22;
  for (; p >= 0; p--) {
    if (u32(tail, p) === 0x06054b50 && p + 22 + u16(tail, p + 20) === tailSize) break;
  }
  check(p >= 0, 'missing ZIP end-of-central-directory record');
  const count = u16(tail, p + 10);
  const length = u32(tail, p + 12);
  const offset = u32(tail, p + 16);
  check(count !== 0xffff && length !== 0xffffffff && offset !== 0xffffffff, 'ZIP64 is not supported');
  check(u16(tail, p + 4) === 0 && u16(tail, p + 6) === 0 && count === u16(tail, p + 8),
    'multi-disk ZIP is not supported');
  check(length <= 64 * 1024 * 1024 && offset + length === size - tailSize + p,
    'inconsistent or oversized ZIP directory');
  const dir = read(offset, length);
  const entries = [];
  let cursor = 0;
  for (let i = 0; i < count; i++) {
    check(cursor + 46 <= length && u32(dir, cursor) === 0x02014b50, 'invalid ZIP directory entry');
    const start = cursor + 46;
    const end = start + u16(dir, cursor + 28);
    const next = end + u16(dir, cursor + 30) + u16(dir, cursor + 32);
    check(next <= length && u16(dir, cursor + 34) === 0, 'invalid ZIP entry length or disk number');
    const name = dir.subarray(start, end).toString('utf8');
    check(!name.includes('\0'), 'NUL in ZIP entry name');
    const entry = {
      name, flags: u16(dir, cursor + 8), method: u16(dir, cursor + 10),
      crc: u32(dir, cursor + 16), packed: u32(dir, cursor + 20),
      size: u32(dir, cursor + 24), local: u32(dir, cursor + 42),
    };
    check(![entry.size, entry.packed, entry.local].includes(0xffffffff), 'ZIP64 entry is not supported');
    entries.push(entry);
    cursor = next;
  }
  check(cursor === length, 'ZIP entry count disagrees with directory length');
  return { entries, offset };
}

function payload(read, entry, directoryOffset) {
  const { name, local, packed, size, flags, method, crc } = entry;
  check(packed <= MAX_MEMBER && size <= MAX_MEMBER, 'native entry exceeds 256 MiB limit');
  check(!(flags & 1) && (method === 0 || method === 8), 'encrypted or unsupported ZIP member');
  const header = read(local, 30);
  check(u32(header, 0) === 0x04034b50 && u16(header, 6) === flags && u16(header, 8) === method,
    'invalid or inconsistent local ZIP header');
  const nameLength = u16(header, 26);
  const offset = local + 30 + nameLength + u16(header, 28);
  check(offset + packed <= directoryOffset, 'ZIP member overlaps directory or extends outside file');
  check(read(local + 30, nameLength).equals(Buffer.from(name)), 'ZIP member name mismatch');
  // Bit 3 means the values may instead follow the data in a descriptor.
  if (!(flags & 8)) {
    check(u32(header, 14) === crc && u32(header, 18) === packed && u32(header, 22) === size,
      'ZIP member checksum or lengths disagree with directory');
  }
  const raw = read(offset, packed);
  const data = method === 0 ? raw : inflateRawSync(raw, { maxOutputLength: Math.max(size, 1) });
  check(data.length === size && crc32(data) === crc, 'ZIP member length or CRC-32 mismatch');
  return { data, offset };
}

// Resolve actual DT_NEEDED references, not an arbitrary string found in debug data.
function dependencies(data, loads, dynamic) {
  if (!dynamic) return [];
  const { off, size } = dynamic;
  check(size % 16 === 0 && size <= 1024 * 1024, 'invalid PT_DYNAMIC size');
  let address, length, ended = false;
  const names = [];
  for (let i = off; i < off + size; i += 16) {
    const tag = u64(data, i);
    const value = u64(data, i + 8);
    if (tag === 0n) { ended = true; break; }
    if (tag === 1n) names.push(value);
    if (tag === 5n) address = value;
    if (tag === 10n) length = value;
  }
  check(ended, 'unterminated PT_DYNAMIC');
  if (!names.length) return [];
  check(address !== undefined && length && names.length <= 4096, 'invalid dynamic dependency table');
  const load = loads.find(x => address >= x.addr && address + length <= x.addr + BigInt(x.size));
  check(load, 'DT_STRTAB is not backed by a PT_LOAD file range');
  const start = load.off + Number(address - load.addr);
  return names.map(index => {
    check(index < length, 'DT_NEEDED outside string table');
    const pos = start + Number(index);
    const slice = data.subarray(pos, Math.min(start + Number(length), pos + 4096));
    const end = slice.indexOf(0);
    check(end > 0, 'empty or unterminated DT_NEEDED name');
    return slice.toString('utf8', 0, end);
  });
}

export function inspectElf(name, data) {
  check(data.length >= 64, 'truncated ELF header');
  check(u32(data, 0) === 0x464c457f, 'not an ELF file (placeholder or wrong file?)');
  check(data[4] === 2 && data[5] === 1 && data[6] === 1 && u32(data, 20) === 1,
    'expected ELF64 little-endian version 1');
  const type = u16(data, 16);
  const machine = u16(data, 18);
  check(machine === 183, 'expected AArch64 e_machine=183, got ' + machine);
  // The tracee loader is an executable intentionally installed under a .so name.
  check(type === 3 || (type === 2 && name === 'libproot-loader.so'),
    'expected ET_DYN or the PRoot ET_EXEC loader, got e_type=' + type);
  const phoff = Number(u64(data, 32));
  const count = u16(data, 56);
  check(u16(data, 52) === 64 && u16(data, 54) === 56 && count > 0 && count <= 1024,
    'invalid ELF header or program-header dimensions');
  check(phoff >= 64 && phoff + count * 56 <= data.length, 'program-header table outside ELF file');
  const issues = [], loads = [], alignments = [];
  let dynamic;
  for (let i = 0; i < count; i++) {
    const p = phoff + i * 56;
    const kind = u32(data, p);
    if (![1, 2, 3].includes(kind)) continue;
    const off = Number(u64(data, p + 8));
    const size = Number(u64(data, p + 32));
    check(off + size <= data.length, 'segment #' + i + ' exceeds ELF file length');
    if (kind === 2) {
      check(!dynamic, 'multiple PT_DYNAMIC segments');
      dynamic = { off, size };
    } else if (kind === 3) {
      check(size > 0 && size <= 4096, 'invalid PT_INTERP size');
      if (/ld-linux|ld-musl/.test(data.toString('utf8', off, off + size))) {
        issues.push('non-Android PT_INTERP; rebuild host payload for Android/Bionic');
      }
    } else {
      const addr = u64(data, p + 16);
      const mem = u64(data, p + 40);
      const align = u64(data, p + 48);
      const label = 'PT_LOAD #' + i + ': ';
      check(BigInt(size) <= mem && addr + mem <= (1n << 64n), label + 'invalid memory size');
      loads.push({ addr, off, size });
      alignments.push(align <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(align) : String(align));
      if (align < BigInt(PAGE) || (align & (align - 1n))) {
        issues.push(label + 'p_align=' + align + '; rebuild with power-of-two alignment >= 16384 (16 KiB)');
      } else if ((addr - BigInt(off)) % align) {
        issues.push(label + 'p_vaddr and p_offset are not congruent modulo ' + align);
      }
    }
  }
  check(loads.some(x => x.size > 0), 'no file-backed PT_LOAD');
  const needed = dependencies(data, loads, dynamic);
  const glibc = new Set(['libc.so.6', 'libpthread.so.0', 'libdl.so.2', 'libm.so.6', 'librt.so.1']);
  for (const dep of needed) {
    if (glibc.has(dep)) issues.push('DT_NEEDED=' + dep + '; rebuild host payload for Android/Bionic');
  }
  return { type: type === 3 ? 'ET_DYN' : 'ET_EXEC', machine, alignments, needed, issues };
}

// Reuse the same checked, read-only archive handle for DEX and JNI comparisons.
export function withCheckedArchive(path, visit) {
  const fd = openSync(path, 'r');
  try {
    const stat = fstatSync(fd);
    check(stat.isFile(), 'expected a regular archive file');
    const read = (pos, length) => {
      check(pos >= 0 && length >= 0 && pos + length <= stat.size, 'ZIP offset outside file');
      const bytes = Buffer.allocUnsafe(length);
      for (let i = 0; i < length;) {
        const n = readSync(fd, bytes, i, length - i, pos + i);
        check(n > 0, 'unexpected end of ZIP file');
        i += n;
      }
      return bytes;
    };
    const { entries, offset } = directory(read, stat.size);
    const sha256 = () => {
      const hash = createHash('sha256');
      const step = 1024 * 1024;
      for (let at = 0; at < stat.size; at += step) {
        hash.update(read(at, Math.min(step, stat.size - at)));
      }
      return hash.digest('hex');
    };
    return visit(entries, entry => payload(read, entry, offset), sha256);
  } finally {
    closeSync(fd);
  }
}

export function verifyArchive(path, { profile = 'baseline', required = [], directZip = false } = {}) {
  check(['baseline', 'arm64', 'aar'].includes(profile), 'unknown --profile: ' + profile);
  check(!directZip || profile !== 'aar', '--direct-zip is only meaningful for an APK');
  check(required.every(x => NAME.test(x)), '--require expects a plain native library name, e.g. libapp.so');
  const expected = new Set([...(profile === 'baseline' ? BASELINE : []), ...required]);
  const root = profile === 'aar' ? 'jni' : 'lib';
  const seen = new Set(), files = [], issues = [];
  withCheckedArchive(path, (entries, readMember) => {
    let total = 0;
    for (const entry of entries) {
      const full = entry.name;
      if (!full.startsWith(root + '/') || !full.endsWith('.so')) continue;
      const parts = full.split('/');
      const [, abi, name] = parts;
      if (parts.length !== 3 || !NAME.test(name)) {
        issues.push('invalid native ZIP entry: ' + JSON.stringify(full));
        continue;
      }
      if (abi !== ABI) {
        if (profile !== 'aar') issues.push(JSON.stringify(full) + ': unexpected ABI; expected only ' + ABI);
        continue;
      }
      if (seen.has(name)) {
        issues.push('duplicate ZIP entry: ' + full);
        continue;
      }
      seen.add(name);
      total += Math.max(entry.packed, entry.size);
      if (total > MAX_TOTAL || seen.size > 512) {
        issues.push('native payloads exceed audit limit (512 entries / 1 GiB)');
        break;
      }
      const item = { entry: full, bytes: entry.size, stored: entry.method === 0, issues: [] };
      files.push(item);
      try {
        const member = readMember(entry);
        item.zipDataOffset = member.offset;
        item.sha256 = createHash('sha256').update(member.data).digest('hex');
        Object.assign(item, inspectElf(name, member.data));
        if (directZip && (!item.stored || member.offset % PAGE)) {
          item.issues.push('direct mapping requires uncompressed data at a 16 KiB ZIP offset; actual offset ' +
            member.offset);
        }
      } catch (error) {
        item.issues.push(error.message);
      }
      issues.push(...item.issues.map(x => full + ': ' + x));
    }
  });
  if (!seen.size) issues.push('no native .so entries under ' + root + '/' + ABI + '/');
  for (const name of expected) {
    if (!seen.has(name)) issues.push('missing required entry ' + root + '/' + ABI + '/' + name);
  }
  return { ok: issues.length === 0, profile, abi: ABI, pageBytes: PAGE, directZip, files, issues };
}

const usage = [
  'node ops/verify_native_apk.mjs [options] <single.apk|dependency.aar>',
  '  --profile baseline|arm64|aar  v0.46 APK (default), replacement APK or ARM64 AAR slice',
  '  --require LIB.so              require an additional filename (repeatable)',
  '  --direct-zip                  also test uncompressed, 16 KiB-aligned APK entry data',
  '  --json                        print one machine-readable report',
].join('\n');

function main() {
  const args = process.argv.slice(2);
  let report, status;
  try {
    const { values, positionals } = parseArgs({
      args, allowPositionals: true, options: {
        profile: { type: 'string' }, require: { type: 'string', multiple: true },
        'direct-zip': { type: 'boolean' }, json: { type: 'boolean' }, help: { type: 'boolean' },
      },
    });
    if (values.help) { console.log(usage); return 0; }
    check(positionals.length === 1, usage);
    report = verifyArchive(positionals[0], {
      profile: values.profile, required: values.require, directZip: values['direct-zip'],
    });
    status = report.ok ? 0 : 1;
  } catch (error) {
    report = { ok: false, files: [], issues: [error.message] };
    status = 2;
  }
  if (args.includes('--json')) {
    console.log(JSON.stringify(report));
  } else {
    for (const file of report.files) {
      console.log(file.entry, file.type ?? '?', 'PT_LOAD=' + JSON.stringify(file.alignments ?? []),
        'sha256=' + (file.sha256 ?? '?'));
    }
    for (const issue of report.issues) console.error('FAIL: ' + issue);
    console.log(report.ok ? 'PASS:' : 'FAIL:', report.files.length,
      'native entries; static checks only, not proof of installation or 16 KiB runtime support.');
  }
  return status;
}

if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  process.exitCode = main();
}
