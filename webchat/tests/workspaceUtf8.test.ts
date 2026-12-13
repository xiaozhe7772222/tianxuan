import assert from "node:assert/strict";
import test from "node:test";
import { inspectWrite, limits } from "./contracts/workspaceBoundary.ts";
import { syntheticUtf8File } from "./contracts/workspaceUtf8.ts";

const encode = (text: string) => new TextEncoder().encode(text);
const raw = (...bytes: number[]) => Uint8Array.from(bytes);
const replacement = raw(0xef, 0xbf, 0xbd);
const badHigh = raw(0xed, 0xa0, 0x80);
const make = (bytes: Uint8Array) => syntheticUtf8File(bytes, limits);

function refusesOriginal(bytes: Uint8Array) {
  const { boundary, fixture } = make(bytes);
  const denied = boundary.open();
  assert.equal(denied.kind, "unverified-utf8");
  assert.equal(boundary.editorText(denied), null);
  assert.equal(boundary.stage(denied, "valid draft"), "unverified-read");
  assert.equal(fixture.stages(), 0);
  assert.deepEqual(fixture.bytes(), bytes);
}

function preservesOriginal(bytes: Uint8Array, expected: string) {
  const { boundary, fixture } = make(bytes);
  const ticket = boundary.open();
  assert.equal(ticket.kind, "checked");
  assert.equal(boundary.editorText(ticket), expected);
  assert.equal(boundary.stage(ticket, expected), "staged");
  assert.equal(fixture.stages(), 1);
  assert.deepEqual(fixture.bytes(), bytes);
  assert.equal(boundary.editorText(ticket), null);
  assert.equal(boundary.editorText(boundary.open()), expected);
}

test("UTF-8 preflight: a real U+FFFD can be edited; equal-length corrupt originals cannot", () => {
  preservesOriginal(replacement, "\ufffd");
  preservesOriginal(raw(0x41, ...replacement, 0x42), "A\ufffdB");
  for (const bytes of [badHigh, raw(0xed, 0xbf, 0xbf), raw(0xf0, 0x90, 0x80),
    raw(0x41, ...badHigh, 0x42)]) refusesOriginal(bytes);
  const { boundary, fixture } = make(replacement);
  const ticket = boundary.open();
  assert.equal(boundary.stage(ticket, "changed\ufffd"), "staged");
  assert.deepEqual(fixture.bytes(), encode("changed\ufffd"));
});

test("UTF-8 preflight: empty text, controls, BOMs, mixed line endings and literal escapes are not normalized", () => {
  for (const text of ["", "?", "\\ufffd", "🙂", "\0", "\ufffd\ufffd", "\ufeff", "\ufeff\ufeffA",
    "\ufeff\ufffd", "\ufeffa\r\nb\rc\n\0e\u0301🙂\ufffd"]) preservesOriginal(encode(text), text);
  for (const n of [8190, 8191, 8192]) {
    const prefix = "a".repeat(n);
    preservesOriginal(encode(prefix + "\ufffd"), prefix + "\ufffd");
    refusesOriginal(raw(...encode(prefix), ...badHigh));
  }
});

test("UTF-8 preflight: every isolated byte and every two-byte input has the expected strict outcome", () => {
  let valid = 0, refused = 0;
  for (let a = 0; a < 256; a++) {
    for (let b = -1; b < 256; b++) {
      const bytes = b < 0 ? raw(a) : raw(a, b);
      const ascii = a < 0x80 && b < 0x80;
      const pair = a >= 0xc2 && a <= 0xdf && b >= 0x80 && b <= 0xbf;
      if (ascii || pair) {
        const text = pair ? String.fromCodePoint((a & 31) << 6 | b & 63) : String.fromCharCode(...bytes);
        preservesOriginal(bytes, text);
        valid++;
      } else {
        refusesOriginal(bytes);
        refused++;
      }
    }
  }
  assert.deepEqual([valid, refused], [18_432, 47_360]);
});

test("UTF-8 preflight: all structured triples and all valid four-byte prefixes at EOF", () => {
  let valid = 0, surrogate = 0, overlong = 0, truncated = 0;
  for (let a = 0xe0; a <= 0xf4; a++) {
    for (let b = 0x80; b <= 0xbf; b++) {
      if ((a === 0xf0 && b < 0x90) || (a === 0xf4 && b > 0x8f)) continue;
      for (let c = 0x80; c <= 0xbf; c++) {
        const bytes = raw(a, b, c);
        if (a >= 0xf0) {
          refusesOriginal(bytes);
          truncated++;
        } else if (a === 0xed && b >= 0xa0) {
          refusesOriginal(bytes);
          surrogate++;
        } else if (a === 0xe0 && b < 0xa0) {
          refusesOriginal(bytes);
          overlong++;
        } else {
          preservesOriginal(bytes, String.fromCodePoint((a & 15) << 12 | (b & 63) << 6 | c & 63));
          valid++;
        }
      }
    }
  }
  assert.deepEqual([valid, surrogate, overlong, truncated], [61_440, 2048, 2048, 16_384]);
});

test("UTF-8 preflight: every supplementary scalar is preserved; out-of-range sequences are refused", () => {
  let scalars = 0;
  for (let first = 0x10000; first < 0x110000; first += 0x800) {
    const text = String.fromCodePoint(...Array.from({ length: 0x800 }, (_, i) => first + i));
    preservesOriginal(encode(text), text);
    scalars += 0x800;
  }
  assert.equal(scalars, 1_048_576);
  for (const bytes of [raw(0xf0, 0x8f, 0xbf, 0xbf), raw(0xf4, 0x90, 0x80, 0x80),
    raw(0xf5, 0x80, 0x80, 0x80), raw(0xf0, 0x90, 0x41, 0x80)]) refusesOriginal(bytes);
});

test("UTF-8 preflight: legacy payloads, self-declared status and copied or foreign tickets are never evidence", () => {
  const { boundary, fixture } = make(replacement);
  const ticket = boundary.open();
  assert.ok(Object.isFrozen(ticket));
  for (const candidate of [undefined, null, false, true, "\ufffd", "", { content: "" }, { content: "plain" },
    { content: "\ufffd", size: 3 }, { content: "\ufffd", strict: true }, { saved: true },
    { kind: "checked" }, { ...ticket }, JSON.parse(JSON.stringify(ticket)), make(replacement).boundary.open(),
    Object.create(ticket), new Proxy(ticket, {}), { get content() { throw new Error("must not inspect"); } }]) {
    assert.equal(boundary.editorText(candidate), null);
    assert.equal(boundary.stage(candidate, "valid"), "unverified-read");
  }
  assert.equal(fixture.stages(), 0);
  assert.deepEqual(fixture.bytes(), replacement);
  assert.equal(boundary.editorText(ticket), "\ufffd");
});

test("UTF-8 preflight: a valid read cannot overwrite a malformed same-size replacement", () => {
  const { boundary, fixture } = make(replacement);
  const ticket = boundary.open();
  assert.equal(boundary.editorText(ticket), "\ufffd");
  fixture.replace(badHigh);
  assert.equal(boundary.editorText(ticket), null);
  assert.equal(boundary.stage(ticket, "\ufffd"), "unverified-utf8");
  assert.equal(boundary.stage(ticket, "new text"), "unverified-utf8");
  assert.equal(boundary.open().kind, "unverified-utf8");
  assert.deepEqual(fixture.bytes(), badHigh);
  assert.equal(fixture.stages(), 0);
  fixture.replace(replacement);
  assert.equal(boundary.stage(ticket, "new text"), "changed");
  assert.equal(boundary.stage(boundary.open(), "new text"), "staged");
});

test("UTF-8 preflight: tickets bind the specific opening generation, not equal text or a reused length", () => {
  const { boundary, fixture } = make(encode("old"));
  const a = boundary.open(), b = boundary.open();
  assert.equal(boundary.stage(a, "new"), "staged");
  assert.equal(boundary.editorText(b), null);
  assert.equal(boundary.stage(a, "again"), "changed");
  assert.equal(boundary.stage(b, "overwrite"), "changed");
  const current = boundary.open();
  fixture.replace(encode("new"));
  assert.equal(boundary.stage(current, "same bytes, new identity"), "changed");
  assert.deepEqual(fixture.bytes(), encode("new"));
  assert.equal(fixture.stages(), 1);
});

test("UTF-8 preflight: a rejected draft never consumes the valid read or repairs an isolated surrogate", () => {
  const { boundary, fixture } = make(encode("keep"));
  const ticket = boundary.open();
  for (let i = 0xd800; i <= 0xdfff; i++) {
    assert.equal(boundary.stage(ticket, "a" + String.fromCharCode(i) + "b"), "invalid-draft");
  }
  for (const value of [null, {}, [], 0, false, undefined]) assert.equal(boundary.stage(ticket, value), "invalid-draft");
  assert.equal(fixture.stages(), 0);
  assert.equal(boundary.editorText(ticket), "keep");
  assert.deepEqual(fixture.bytes(), encode("keep"));
  assert.equal(boundary.stage(ticket, "🙂\ufffd"), "staged");
  assert.deepEqual(fixture.bytes(), encode("🙂\ufffd"));
});

test("UTF-8 preflight: input views and inspection copies do not alias the mock's private bytes", () => {
  const storage = Buffer.from([0x80, 0xef, 0xbf, 0xbd, 0x80]);
  const { boundary, fixture } = make(storage.subarray(1, 4));
  storage.fill(0);
  fixture.bytes().fill(0);
  const ticket = boundary.open();
  assert.equal(boundary.editorText(ticket), "\ufffd");
  const fresh = Buffer.from("new");
  fixture.replace(fresh);
  fresh.fill(0);
  assert.equal(boundary.editorText(boundary.open()), "new");
  assert.equal(boundary.stage(ticket, "discarded"), "changed");
  assert.throws(() => make("not bytes" as any), /synthetic bytes required/);
});

test("UTF-8 preflight: host byte and unit bounds stay distinct from browser envelope size", () => {
  const exact = "🙂".repeat(limits.fileReadBytes / 4);
  const { boundary, fixture } = make(encode(exact));
  const ticket = boundary.open();
  assert.equal(boundary.editorText(ticket), exact);
  assert.equal(inspectWrite("/workspace/demo/example", exact).requestBody, "over");
  assert.equal(boundary.stage(ticket, exact + "a"), "cannot-reopen");
  assert.equal(boundary.stage(ticket, "a".repeat(limits.fileWriteUtf16Units + 1)), "write-limit");
  assert.equal(fixture.stages(), 0);
  assert.equal(boundary.stage(ticket, exact), "staged");
  const again = boundary.open();
  fixture.replace(new Uint8Array(limits.fileReadBytes + 1));
  const large = boundary.open();
  assert.equal(large.kind, "read-limit");
  assert.equal(boundary.editorText(large), null);
  assert.equal(boundary.stage(again, "x"), "read-limit");
  assert.equal(boundary.stage(large, "x"), "unverified-read");
  assert.equal(fixture.stages(), 1);
});
