// Read-only check for TianXuan's current Vite single-page layout. No network,
// archive extraction, package dependencies, or changes to Android assets.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { closeSync, fstatSync, lstatSync, openSync, readFileSync, readdirSync, readSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { crc32, inflateRawSync } from "node:zlib";

const APK_PREFIX = "assets/webchat/";
const SOURCE = resolve(import.meta.dirname, "../../app/src/main/assets/webchat");

export function readBundle(root) {
  const files = new Map();
  for (const dir of ["", "assets"]) {
    const base = join(root, dir);
    assert(lstatSync(base).isDirectory(), "expected a real directory: " + base);
    for (const entry of readdirSync(base, { withFileTypes: true })) {
      if (!dir && entry.name === "assets" && entry.isDirectory()) continue;
      const key = dir ? dir + "/" + entry.name : entry.name;
      assert(entry.isFile(), "unexpected directory or link: " + key);
      files.set(key, readFileSync(join(base, entry.name)));
    }
  }
  return files;
}

// Match only this build's Vite tags, not arbitrary HTML. Additional chunks,
// alternate attribute layouts, or new asset types require an explicit review.
export function checkEntry(files) {
  const page = files.get("index.html")?.toString("utf8");
  assert(page, "missing index.html");
  const tags = page.match(/<(?:base|script|link)\b[^>]*>/gi) ?? [];
  const refs = page.match(/\b(?:src|href)\s*=/gi) ?? [];
  assert(tags.length === 2 && refs.length === 2, "unexpected HTML references");
  const js = /^<script type="module" crossorigin src="\.\/(assets\/index-[A-Za-z0-9_-]+\.js)">$/.exec(tags[0])?.[1];
  const css = /^<link rel="stylesheet" crossorigin href="\.\/(assets\/index-[A-Za-z0-9_-]+\.css)">$/.exec(tags[1])?.[1];
  assert(js && css, "expected local Vite module and stylesheet");
  assert(files.size === 3 && files.get(js)?.length && files.get(css)?.length,
    "missing, empty or unreferenced WebChat assets");
}

export function checkDist(source, dist) {
  assert.equal(dist.size, source.size, "Vite file count differs");
  for (const [name, bytes] of source) {
    assert(dist.get(name)?.equals(bytes), "Vite bytes or path differ: " + name);
  }
}

// APKs use ZIP central directory offsets. Use them even when a data descriptor
// follows the payload or an APK signing block precedes the central directory.
// Only decompress known WebChat entries and bound output by the expected length.
// This checks asset parity, not ZIP validity in general or APK signatures.
export function checkArchive(source, size, read) {
  const tailLength = Math.min(size, 22 + 0xffff);
  const tail = read(size - tailLength, tailLength);
  let eocd = tailLength - 22;
  while (eocd >= 0 && (tail.readUInt32LE(eocd) !== 0x06054b50 ||
    eocd + 22 + tail.readUInt16LE(eocd + 20) !== tailLength)) eocd--;
  assert(eocd >= 0, "missing ZIP end record");
  const count = tail.readUInt16LE(eocd + 10);
  const centralSize = tail.readUInt32LE(eocd + 12);
  const start = tail.readUInt32LE(eocd + 16);
  const end = size - tailLength + eocd;
  assert(tail.readUInt32LE(eocd + 4) === 0 && tail.readUInt16LE(eocd + 8) === count &&
    count !== 0xffff && start !== 0xffffffff && centralSize !== 0xffffffff,
    "split archives and ZIP64 are not supported");
  assert(start + centralSize === end, "wrong ZIP central directory length");

  const found = new Set();
  let offset = start;
  for (let i = 0; i < count; i++) {
    assert(offset + 46 <= end, "truncated ZIP directory");
    const entry = read(offset, 46);
    assert.equal(entry.readUInt32LE(0), 0x02014b50, "bad ZIP directory signature");
    assert.equal(entry.readUInt16LE(34), 0, "split ZIP member");
    const nameLength = entry.readUInt16LE(28);
    const next = offset + 46 + nameLength + entry.readUInt16LE(30) + entry.readUInt16LE(32);
    assert(next <= end, "ZIP name outside directory");
    const name = read(offset + 46, nameLength).toString("utf8");
    offset = next;
    if (!name.startsWith(APK_PREFIX) || name.endsWith("/")) continue;
    const key = name.slice(APK_PREFIX.length);
    const expected = source.get(key);
    assert(expected && !found.has(key), "unexpected or duplicate APK entry: " + key);
    found.add(key);

    const flags = entry.readUInt16LE(8);
    const method = entry.readUInt16LE(10);
    const packed = entry.readUInt32LE(20);
    const localOffset = entry.readUInt32LE(42);
    assert(!(flags & 1) && (method === 0 || method === 8), "unsupported encryption or compression");
    assert(entry.readUInt32LE(24) === expected.length && packed <= expected.length + 65536,
      "unexpected APK size: " + key);
    assert(localOffset + 30 <= start, "ZIP local header outside file data");
    const local = read(localOffset, 30);
    assert(local.readUInt32LE(0) === 0x04034b50 && local.readUInt16LE(6) === flags &&
      local.readUInt16LE(8) === method && local.readUInt16LE(26) === nameLength,
      "inconsistent ZIP local header: " + key);
    if (!(flags & 8)) {
      assert(local.readUInt32LE(14) === entry.readUInt32LE(16) && local.readUInt32LE(18) === packed &&
        local.readUInt32LE(22) === expected.length, "inconsistent local ZIP sizes or CRC: " + key);
    }
    const at = localOffset + 30 + nameLength + local.readUInt16LE(28);
    assert(at + packed <= start && read(localOffset + 30, nameLength).equals(Buffer.from(name)),
      "inconsistent ZIP path or offset: " + key);
    const data = read(at, packed);
    const bytes = method === 0 ? data : inflateRawSync(data, { maxOutputLength: expected.length });
    assert(bytes.equals(expected), "APK content differs: " + key);
    assert.equal(crc32(bytes), entry.readUInt32LE(16), "APK CRC differs: " + key);
  }
  assert.equal(offset, end, "incomplete ZIP directory");
  assert.equal(found.size, source.size, "missing APK WebChat entries");
}

function checkApkFile(source, path) {
  const fd = openSync(path, "r");
  try {
    const stat = fstatSync(fd);
    assert(stat.isFile(), "expected an APK file");
    checkArchive(source, stat.size, (offset, length) => {
      const result = Buffer.alloc(length);
      for (let done = 0; done < length;) {
        const n = readSync(fd, result, done, length - done, offset + done);
        assert(n, "truncated APK");
        done += n;
      }
      return result;
    });
  } finally {
    closeSync(fd);
  }
}

function main() {
  const { values } = parseArgs({ options: { dist: { type: "string" }, apk: { type: "string" } } });
  assert(values.dist || values.apk, "provide --dist <directory>, --apk <file>, or both");
  const source = readBundle(SOURCE);
  checkEntry(source);
  if (values.dist) checkDist(source, readBundle(values.dist));
  if (values.apk) checkApkFile(source, values.apk);
  for (const [name, bytes] of source) {
    console.log(createHash("sha256").update(bytes).digest("hex"), bytes.length, name);
  }
  console.log("Matched Android source with", [values.dist && "Vite dist",
    values.apk && "APK WebChat entries"].filter(Boolean).join(" and "));
}

if (process.argv[1] && pathToFileURL(resolve(process.argv[1])).href === import.meta.url) {
  try {
    main();
  } catch (error) {
    console.error("WebChat asset check failed:", error.message);
    process.exitCode = 1;
  }
}
