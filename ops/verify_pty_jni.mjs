#!/usr/bin/env node
// Static, name-based binding check for the v0.46.0 NativePty contract.
// Does not install the APK, call dlopen, execute a native method, or spawn a shell.
import { createHash } from 'node:crypto';
import { realpathSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { inspectElf, withCheckedArchive } from './verify_native_apk.mjs';

const CLASS = 'Ltop/wkbin/tianxuan/runtime/pty/NativePty;';
const SYMBOL = 'Java_' + CLASS.slice(1, -1).replaceAll('/', '_') + '_';
const LIB = 'lib/arm64-v8a/libpty_native.so';
const CONTRACT = new Map([
  ['openAndExec', '([Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;II)[I'],
  ['readFd', '(I[B)I'], ['writeFd', '(I[BII)I'], ['resizeFd', '(III)I'],
  ['killPid', '(II)I'], ['waitPid', '(I)V'], ['closeFd', '(I)V'],
]);
const check = (ok, message) => { if (!ok) throw new Error(message); };
const u16 = (b, p) => b.readUInt16LE(p);
const u32 = (b, p) => b.readUInt32LE(p);
const u64 = (b, p) => b.readBigUInt64LE(p);
const range = (b, offset, n) => {
  check(Number.isSafeInteger(offset) && Number.isSafeInteger(n) && offset >= 0 &&
    n >= 0 && offset + n <= b.length, 'table or entry outside input');
  return offset;
};

function terminated(b, start, end) {
  check(start < end, 'string offset outside table');
  const part = b.subarray(start, Math.min(end, start + 4096));
  const zero = part.indexOf(0);
  check(zero >= 0, 'unterminated or oversized name');
  return part.toString('utf8', 0, zero);
}

// Inspect class_defs and encoded_methods, not a string-table search: other
// dex files may merely reference the target without defining any JNI methods.
export function dexDefinitions(b) {
  check(b.length >= 112 && /^dex\n0(?:35|37|38|39|40)\x00$/.test(b.toString('latin1', 0, 8)),
    'expected a standard DEX 035/037–040 file');
  check(u32(b, 32) === b.length && u32(b, 36) === 112 && u32(b, 40) === 0x12345678,
    'invalid DEX length, header size or endianness');
  function table(pos, stride) {
    const count = u32(b, pos);
    const start = range(b, u32(b, pos + 4), count * stride);
    return index => {
      check(index >= 0 && index < count, 'DEX index out of range');
      return start + index * stride;
    };
  }
  function uleb(cursor) {
    let value = 0;
    for (let i = 0; i < 5; i++) {
      const byte = b[range(b, cursor.at++, 1)];
      check(i < 4 || byte <= 15, 'invalid DEX ULEB128');
      value += (byte & 127) * 2 ** (7 * i);
      if (!(byte & 128)) return value;
    }
    throw new Error('invalid DEX ULEB128');
  }
  const strings = table(56, 4), types = table(64, 4), protos = table(72, 12);
  const methods = table(88, 8), classes = table(96, 32);
  const string = index => {
    const pos = { at: u32(b, strings(index)) };
    uleb(pos); // UTF-16 size; all names in the binding contract itself are ASCII.
    return terminated(b, pos.at, b.length);
  };
  const type = index => string(u32(b, types(index)));
  function prototype(index) {
    const p = protos(index);
    const args = u32(b, p + 8);
    const count = args === 0 ? 0 : u32(b, range(b, args, 4));
    check(count <= 255, 'excessive JNI prototype arity');
    if (count) range(b, args + 4, count * 2);
    let params = '';
    for (let i = 0; i < count; i++) params += type(u16(b, args + 4 + i * 2));
    return '(' + params + ')' + type(u32(b, p + 4));
  }
  const found = [];
  const count = u32(b, 96);
  check(count <= 65536, 'too many DEX classes');
  for (let i = 0; i < count; i++) {
    const def = classes(i);
    const owner = u32(b, def);
    if (type(owner) !== CLASS) continue;
    const cursor = { at: u32(b, def + 24) };
    check(cursor.at >= 112, 'NativePty has no valid class_data_item');
    const [statics, fields, direct, virtual] = Array.from({ length: 4 }, () => uleb(cursor));
    check(!found.length && direct + virtual <= 256, 'duplicate or oversized NativePty class');
    check(statics + fields <= u32(b, 80) && direct + virtual <= u32(b, 88),
      'NativePty class_data counts exceed DEX tables');
    for (let j = 0; j < statics + fields; j++) { uleb(cursor); uleb(cursor); }
    const declared = [];
    // Method indexes restart at zero for each encoded method list.
    for (const n of [direct, virtual]) {
      let index = 0;
      for (let j = 0; j < n; j++) {
        index += uleb(cursor);
        const flags = uleb(cursor);
        const code = uleb(cursor);
        const p = methods(index);
        check(u16(b, p) === owner, 'NativePty method belongs to a different DEX class');
        if (!(flags & 0x100)) continue;
        check(code === 0, 'native declaration unexpectedly contains bytecode');
        declared.push({ name: string(u32(b, p + 4)), signature: prototype(u16(b, p + 2)),
          isStatic: Boolean(flags & 8) });
      }
    }
    found.push(declared);
  }
  return found;
}

// Check the linked dynamic symbol table, not the debug symbol table or
// arbitrary string literals. Undefined, local, hidden and non-code entries do not bind.
export function jniExports(b) {
  inspectElf('libpty_native.so', b);
  const offset = Number(u64(b, 40)), count = u16(b, 60);
  check(offset >= 64 && count > 0 && u16(b, 58) === 64, 'ELF section table unavailable');
  range(b, offset, count * 64);
  function section(index) {
    check(index > 0 && index < count, 'invalid ELF section index');
    return offset + index * 64;
  }
  const symbols = new Set();
  let tables = 0;
  for (let index = 1; index < count; index++) {
    const s = section(index);
    if (u32(b, s + 4) !== 11) continue; // SHT_DYNSYM, not SHT_SYMTAB
    const strings = section(u32(b, s + 40));
    check(++tables === 1 && u32(b, strings + 4) === 3, 'invalid dynamic string table');
    const start = Number(u64(b, strings + 24)), length = Number(u64(b, strings + 32));
    range(b, start, length);
    const dyn = Number(u64(b, s + 24)), size = Number(u64(b, s + 32));
    range(b, dyn, size);
    check(u64(b, s + 56) === 24n && size % 24 === 0 && size / 24 <= 100000,
      'invalid dynamic symbol entry size or count');
    for (let p = dyn; p < dyn + size; p += 24) {
      const bind = b[p + 4] >>> 4, kind = b[p + 4] & 15, visibility = b[p + 5] & 3;
      const dest = u16(b, p + 6);
      if (![1, 2].includes(bind) || kind !== 2 || ![0, 3].includes(visibility) || dest === 0) continue;
      const name = terminated(b, start + u32(b, p), start + length);
      if (name !== 'JNI_OnLoad' && !(name.startsWith('Java_') && name.includes('_NativePty_'))) continue;
      const code = section(dest);
      const address = u64(b, p + 8), base = u64(b, code + 16), extent = u64(b, code + 32);
      if ((u64(b, code + 8) & 6n) !== 6n || address < base || address >= base + extent) continue;
      range(b, Number(u64(b, code + 24)), Number(extent));
      symbols.add(name);
      check(symbols.size <= 256, 'excessive JNI export count');
    }
  }
  check(tables === 1, 'missing SHT_DYNSYM for static name-based verification');
  return [...symbols].sort();
}

export function verifyPtyJni(path, expectedDigest) {
  if (expectedDigest !== undefined) check(/^[0-9a-f]{64}$/i.test(expectedDigest), 'expected SHA-256 hex');
  return withCheckedArchive(path, (entries, readMember, sha256) => {
    const issues = [];
    const dex = entries.filter(e => /^classes(?:[2-9]|[1-9]\d+)?\.dex$/.test(e.name));
    const lib = entries.filter(e => e.name === LIB);
    check(dex.length <= 128 && dex.reduce((n, x) => n + Math.max(x.packed, x.size), 0) <= 1024 ** 3,
      'DEX input exceeds 128 files or 1 GiB');
    check(new Set(dex.map(e => e.name)).size === dex.length, 'duplicate DEX entry');
    check(lib.length <= 1, 'duplicate native library');
    const apkSha256 = sha256();
    if (expectedDigest && expectedDigest.toLowerCase() !== apkSha256) issues.push('APK SHA-256 mismatch');
    const definitions = [];
    for (const entry of dex) {
      for (const methods of dexDefinitions(readMember(entry).data)) {
        definitions.push({ dex: entry.name, methods });
      }
    }
    if (definitions.length !== 1) issues.push('expected one ' + CLASS + ' definition; got ' + definitions.length);
    const methods = definitions[0]?.methods ?? [];
    for (const method of methods) {
      if (!CONTRACT.has(method.name)) issues.push('unexpected native declaration: ' + method.name);
    }
    let librarySha256 = null, exports = [];
    if (!lib.length) issues.push('missing ' + LIB);
    else {
      const data = readMember(lib[0]).data;
      librarySha256 = createHash('sha256').update(data).digest('hex');
      exports = jniExports(data);
    }
    const checks = [];
    for (const [name, signature] of CONTRACT) {
      const actual = methods.filter(m => m.name === name);
      const declared = actual.length === 1 && actual[0].signature === signature && !actual[0].isStatic;
      const exported = exports.includes(SYMBOL + name);
      if (!declared) issues.push('expected one instance native method: ' + name + signature);
      if (!exported) issues.push('missing named JNI export: ' + SYMBOL + name);
      checks.push({ name, signature, declared, exported });
    }
    return { ok: !issues.length, apkSha256, librarySha256, dexFiles: dex.map(e => e.name),
      class: CLASS, definitions, library: LIB, exports, checks, issues };
  });
}

const usage = 'node ops/verify_pty_jni.mjs [--json] [--sha256 EXPECTED] <single.apk>';
function main() {
  const args = process.argv.slice(2);
  let report, status;
  try {
    const { values, positionals } = parseArgs({ args, allowPositionals: true, options: {
      json: { type: 'boolean' }, help: { type: 'boolean' }, sha256: { type: 'string' },
    } });
    if (values.help) { console.log(usage); return 0; }
    check(positionals.length === 1, usage);
    report = verifyPtyJni(positionals[0], values.sha256);
    status = report.ok ? 0 : 1;
  } catch (error) {
    report = { ok: false, issues: [error.message] };
    status = 2;
  }
  if (args.includes('--json')) console.log(JSON.stringify(report));
  else {
    if (report.apkSha256) {
      console.log('APK SHA-256:', report.apkSha256);
      console.log('DEX:', report.dexFiles.length, 'files; class owner:', report.definitions.map(d => d.dex).join(', '));
      console.log('ARM64 libpty_native.so SHA-256:', report.librarySha256 ?? '(absent)');
      for (const symbol of report.exports) console.log('export:', symbol);
      for (const c of report.checks) console.log(c.name + c.signature, 'DEX=' + c.declared, 'ELF=' + c.exported);
    }
    for (const issue of report.issues) console.error('FAIL:', issue);
    console.log(report.ok ? 'PASS:' : 'FAIL:', 'static NativePty named bindings only; not a device execution test.');
  }
  return status;
}

if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  process.exitCode = main();
}
