import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { resolve } from "node:path";
import test from "node:test";
import { crc32, deflateRawSync } from "node:zlib";
import { checkArchive, checkDist, checkEntry, readBundle } from "../scripts/verifyAndroidAssets.mjs";

type Member = [string, Buffer];
const root = resolve(import.meta.dirname, "../../app/src/main/assets/webchat");
const source: Map<string, Buffer> = readBundle(root);
const html = source.get("index.html")!.toString("utf8");
const js = [...source.keys()].find(path => path.endsWith(".js"))!;
const css = [...source.keys()].find(path => path.endsWith(".css"))!;

function replace(key: string, bytes: Buffer | string) {
  return new Map(source).set(key, Buffer.from(bytes));
}

function changedScript() {
  const bytes = Buffer.from(source.get(js)!);
  bytes[0] ^= 1;
  return replace(js, bytes);
}

// Minimal ZIP32 fixtures, not Android packages. No disk writes or extraction.
function archive(members: Member[], method = 0, descriptor = false) {
  const parts: Buffer[] = [];
  const index: Buffer[] = [];
  const entries: Member[] = [
    ["assets/not-webchat/data.txt", Buffer.from("ignored")],
    ["assets/webchat/assets/", Buffer.alloc(0)],
    ...members.map(([key, bytes]): Member => ["assets/webchat/" + key, bytes]),
  ];
  let offset = 0;
  for (const [path, data] of entries) {
    const name = Buffer.from(path);
    const packed = method === 8 ? deflateRawSync(data) : data;
    const flags = descriptor ? 8 : 0;
    const sizes = Buffer.alloc(12);
    sizes.writeUInt32LE(crc32(data), 0);
    sizes.writeUInt32LE(packed.length, 4);
    sizes.writeUInt32LE(data.length, 8);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(flags, 6);
    local.writeUInt16LE(method, 8);
    if (!descriptor) sizes.copy(local, 14);
    local.writeUInt16LE(name.length, 26);
    const suffix = descriptor ? sizes : Buffer.alloc(0);
    parts.push(local, name, packed, suffix);

    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(flags, 8);
    central.writeUInt16LE(method, 10);
    sizes.copy(central, 16);
    central.writeUInt16LE(name.length, 28);
    central.writeUInt32LE(offset, 42);
    index.push(central, name);
    offset += local.length + name.length + packed.length + suffix.length;
  }
  const directory = Buffer.concat(index);
  const gap = Buffer.from("opaque data before directory");
  const comment = Buffer.from("comment");
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(entries.length, 8);
  end.writeUInt16LE(entries.length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset + gap.length, 16);
  end.writeUInt16LE(comment.length, 20);
  return Buffer.concat([...parts, gap, directory, end, comment]);
}

function verify(bytes: Buffer) {
  checkArchive(source, bytes.length, (at: number, length: number) => bytes.subarray(at, at + length));
}

test("Android entry resolves to exactly one local module and stylesheet", () => {
  checkEntry(source);
  checkDist(source, new Map(source));
});

test("reject missing, empty and unreferenced assets, including a stale script", () => {
  for (const key of ["index.html", js, css]) {
    const files = new Map(source);
    files.delete(key);
    assert.throws(() => checkEntry(files));
    assert.throws(() => checkEntry(replace(key, "")));
  }
  assert.throws(() => checkEntry(replace("assets/index-stale.js", "stale")));
});

test("reject stale, duplicate, external, parent-relative or redirected HTML references", () => {
  for (const bad of [
    html.replace(js, "assets/index-stale.js"),
    html.replace("./assets/", "https://example.invalid/"),
    html.replace("./assets/", "../assets/"),
    html.replace(" src=", ' src="duplicate" src='),
    html + '<script type="module" src="./' + js + '"></script>',
    '<base href="/elsewhere/">' + html,
  ]) {
    assert.notEqual(bad, html);
    assert.throws(() => checkEntry(replace("index.html", bad)));
  }
});

test("dist comparison checks file count, exact names and full bytes", () => {
  assert.throws(() => checkDist(source, replace("extra", "")), /count/);
  const wrongPath = replace("assets/index-stale.js", source.get(js)!);
  wrongPath.delete(js);
  assert.throws(() => checkDist(source, wrongPath), /path differ/);
  assert.throws(() => checkDist(source, changedScript()), /bytes/);
});

test("ZIP32: stored and Deflate with and without data descriptors, gap and comment", () => {
  for (const method of [0, 8]) {
    for (const descriptor of [false, true]) verify(archive([...source], method, descriptor));
  }
});

test("ZIP32: reject missing, extra and duplicate paths", () => {
  const entries = [...source];
  assert.throws(() => verify(archive(entries.slice(1))), /missing APK/);
  assert.throws(() => verify(archive([...entries, ["assets/index-stale.js", Buffer.from("x")]])), /unexpected/);
  assert.throws(() => verify(archive([...entries, entries[0]])), /duplicate/);
});

test("ZIP32: reject different length, same-size modifications and corrupt CRC", () => {
  assert.throws(() => verify(archive([...replace(js, "short")])), /size/);
  assert.throws(() => verify(archive([...changedScript()], 8)), /content differs/);
  const badCrc = archive([...source], 0, true);
  badCrc[badCrc.lastIndexOf("assets/webchat/" + js) - 46 + 16] ^= 1;
  assert.throws(() => verify(badCrc), /CRC/);
});

test("ZIP32: reject inconsistent local names and invalid central offsets", () => {
  const bytes = archive([...source]);
  bytes[bytes.indexOf("assets/webchat/" + js)] ^= 1;
  assert.throws(() => verify(bytes), /inconsistent ZIP path/);
  const outside = archive([...source]);
  outside.writeUInt32LE(outside.length, outside.lastIndexOf("assets/webchat/" + js) - 46 + 42);
  assert.throws(() => verify(outside), /outside/);
});

test("ZIP32: reject truncated, split, ZIP64 and unsupported compression", () => {
  const bytes = archive([...source]);
  assert.throws(() => verify(bytes.subarray(0, -1)), /missing ZIP end/);
  const end = bytes.length - 22 - "comment".length;
  const split = Buffer.from(bytes);
  split.writeUInt16LE(1, end + 4);
  assert.throws(() => verify(split), /split/);
  const zip64 = Buffer.from(bytes);
  zip64.writeUInt32LE(0xffffffff, end + 16);
  assert.throws(() => verify(zip64), /ZIP64/);
  assert.throws(() => verify(archive([...source], 99)), /compression/);
});

test("CLI: compare files without a build tool, reject missing options", () => {
  const cli = resolve(import.meta.dirname, "../scripts/verifyAndroidAssets.mjs");
  const ok = spawnSync(process.execPath, [cli, "--dist", root], { encoding: "utf8" });
  assert.equal(ok.status, 0, ok.stderr);
  assert.match(ok.stdout, /Matched Android source with Vite dist/);
  const missing = spawnSync(process.execPath, [cli], { encoding: "utf8" });
  assert.equal(missing.status, 1);
  assert.match(missing.stderr, /provide --dist/);
});
