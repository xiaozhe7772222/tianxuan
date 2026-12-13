import assert from "node:assert/strict";
import test from "node:test";
import {
  fileReadLineBytes,
  inspectFile,
  inspectHttpHead,
  inspectIdentity,
  inspectRunBody,
  inspectSingleCommandCapture,
  inspectWrite,
  limits,
} from "./contracts/workspaceBoundary.ts";

const root = { name: "demo", path: "/workspace/demo", isDirectory: true };
const demo = { name: "demo", linuxPath: "/workspace/demo" };
const target = "/workspace/demo/file";
const inspect = (path: string, operation: string) => inspectIdentity([demo], root, path, operation);

test("consistent is a comparison, not a new terminal, network, or filesystem API", () => {
  for (const method of ["list", "conversation"]) {
    assert.equal(inspect(root.path, method), "consistent");
    assert.equal(inspect(root.path + "/sub", method), "consistent");
  }
  for (const method of ["read", "write", "download"]) {
    assert.equal(inspect(target, method), "consistent");
    assert.equal(inspect(root.path, method), "relative_file_required");
  }
  for (const method of ["terminal", "shell", "network", "delete", "append", ""]) {
    assert.equal(inspect(target, method), "unsupported_operation");
  }
});

test("listed path and independent registration must agree; never invent a record", () => {
  assert.equal(inspectIdentity([], root, target, "read"), "unregistered");
  assert.equal(inspectIdentity([{ ...demo, name: "alias" }], root, target, "read"), "unregistered");
  assert.equal(inspectIdentity([{ ...demo, linuxPath: "/workspace/changed" }], root, target, "write"),
    "changed_registration");
  assert.equal(inspectIdentity([demo], { ...root, isDirectory: false }, target, "download"), "invalid_root");
  assert.equal(inspectIdentity([demo, demo], root, target, "read"), "ambiguous_registration");
  assert.equal(inspectIdentity([demo, { ...demo, name: "duplicate" }], root, target, "read"),
    "ambiguous_registration");
});

test("a registered alias cannot be replaced by the first guest segment even if that name exists", () => {
  const other = { name: "alias", linuxPath: "/workspace/demo" };
  const source = { name: "alias", path: "/workspace/demo", isDirectory: true };
  const registry = [other, { name: "demo", linuxPath: "/workspace/other" }];
  for (const operation of ["conversation", "list", "read", "write", "download"]) {
    assert.equal(inspectIdentity(registry, source, target, operation), "alias_mismatch");
    assert.equal(inspectIdentity(registry, source, "/workspace/alias/file", operation), "alias_mismatch");
  }
});

test("nested and shared registration paths do not round-trip as ordinary WebChat roots", () => {
  for (const [path, reason] of [
    ["/workspace/demo/sub", "nested_root"],
    ["/workspace/elsewhere/sub", "nested_root"],
    ["/sdcard/demo", "guest_path_only"],
    ["/root", "guest_path_only"],
    ["/workspace", "guest_path_only"],
    ["/workspaces/demo", "guest_path_only"],
  ]) {
    const row = { ...root, path };
    assert.equal(inspectIdentity([{ ...demo, linuxPath: path }], row, path, "list"), reason);
    assert.equal(inspectIdentity([{ ...demo, linuxPath: path }], row, path + "/file", "write"), reason);
  }
  const nested = { name: "inner", linuxPath: "/workspace/demo/sub" };
  assert.equal(inspectIdentity([demo, nested], root, nested.linuxPath + "/file", "download"),
    "ambiguous_registration");
  assert.equal(inspectIdentity([demo, nested], root, target, "read"), "consistent");
});

test("do not accept a prefix lookalike or silently clean an unstable path", () => {
  for (const path of ["/workspace/demo2/file", "/workspace/Demo/file", "/sdcard/demo/file", "/workspace"]) {
    assert.equal(inspect(path, "write"), "different_root");
  }
  for (const path of ["", "file", target + "/", target + " ", target + "\t", target + "\n",
    target + "\0", target + "\ud800", "/workspace/demo//file", "/workspace/demo/./file",
    "/workspace/demo/../file", "/workspace/demo\\file"]) {
    assert.equal(inspect(path, "read"), "unstable_path");
  }
});

test("valid logical names are not normalized or decoded a second time", () => {
  for (const name of [" a b.txt", "a /b", ".config", "汉🙂", "a+b&c#?", "%2F", "%2e%2e"]) {
    assert.equal(inspect(root.path + "/" + name, "read"), "consistent");
  }
  const composed = { name: "é", path: "/workspace/é", isDirectory: true };
  assert.equal(inspectIdentity([{ name: "é", linuxPath: "/workspace/e\u0301" }], composed,
    composed.path, "list"), "changed_registration");
});

test("project names follow the declared code-unit bound and reserve the shared-storage name", () => {
  const compare = (name: string) => {
    const path = "/workspace/" + name;
    return inspectIdentity([{ name, linuxPath: path }], { name, path, isDirectory: true }, path, "list");
  };
  for (const name of ["示例_2.0-甲", "a".repeat(64), "文".repeat(64), "٢"]) {
    assert.equal(compare(name), "consistent");
  }
  for (const name of ["", "sdcard", "_a", ".a", "two words", "a/b", "a".repeat(65), "𐐀", "💡"]) {
    assert.equal(compare(name), "invalid_root");
  }
});

test("read and download compare the stored file's byte length, not maxChars or the HTTP body", () => {
  assert.equal(limits.requestedReadChars, 64_000);
  for (const n of [0, 63_999, 64_000, 64_001, 2_097_153, 4_194_303, 4_194_304]) {
    assert.deepEqual(inspectFile(n), { read: "within", download: "within" });
  }
  for (const n of [4_194_305, 67_108_863, 67_108_864]) {
    assert.deepEqual(inspectFile(n), { read: "over", download: "within" });
  }
  assert.deepEqual(inspectFile(67_108_865), { read: "over", download: "over" });
});

test("unsafe, nonintegral or missing byte counts do not compare as zero", () => {
  for (const n of [undefined, null, false, "0", NaN, Infinity, -1, 0.5, Number.MAX_SAFE_INTEGER + 1]) {
    assert.deepEqual(inspectFile(n), { read: "unknown", download: "unknown" });
    assert.deepEqual(inspectSingleCommandCapture(n, 0), { stdout: "unknown", stderr: "within" });
  }
});

test("single-command capture has two independent retained prefixes, not one HTTP-sized budget", () => {
  assert.deepEqual(inspectSingleCommandCapture(2_097_152, 2_097_152), { stdout: "within", stderr: "within" });
  assert.deepEqual(inspectSingleCommandCapture(2_097_153, 2_097_151), { stdout: "over", stderr: "within" });
  assert.deepEqual(inspectSingleCommandCapture(0, 2_097_153), { stdout: "within", stderr: "over" });
});

test("maximum line length and total request/head length are separate inclusive limits", () => {
  assert.deepEqual(inspectHttpHead(8_192, [8_192, 8_192, 8_192]), { line: "within", aggregate: "within" });
  assert.deepEqual(inspectHttpHead(8_193, []), { line: "over", aggregate: "within" });
  assert.deepEqual(inspectHttpHead(10, [8_193]), { line: "over", aggregate: "within" });
  assert.deepEqual(inspectHttpHead(8_192, [8_192, 8_192, 8_192, 1]), { line: "within", aggregate: "over" });
  assert.deepEqual(inspectHttpHead(1, [Number.MAX_SAFE_INTEGER]), { line: "over", aggregate: "over" });
  for (const n of [-1, NaN, Infinity, 1.5, Number.MAX_SAFE_INTEGER + 1]) {
    assert.deepEqual(inspectHttpHead(10, [n]), { line: "unknown", aggregate: "unknown" });
  }
});

test("count the encoded file GET line, not JS path length, and do not include CRLF", () => {
  assert.equal(fileReadLineBytes("/workspace/demo/汉 +&?#%2F"),
    "GET /webchat/api/workspaces/file?path=%2Fworkspace%2Fdemo%2F%E6%B1%89+%2B%26%3F%23%252F&maxChars=64000 HTTP/1.1".length);
  assert.equal(fileReadLineBytes(""), "GET /webchat/api/workspaces/file?maxChars=64000 HTTP/1.1".length);
  const exact = target + "a".repeat(8_192 - fileReadLineBytes(target));
  assert.equal(fileReadLineBytes(exact), 8_192);
  assert.equal(inspectHttpHead(fileReadLineBytes(exact), []).line, "within");
  assert.equal(inspectHttpHead(fileReadLineBytes(exact + "x"), []).line, "over");
  assert.equal(inspectHttpHead(fileReadLineBytes(target + "汉".repeat(1_000)), []).line, "over");
});

const base = '{"path":"/workspace/demo/file","content":"","append":false}'.length;

test("PUT counts every JSON field, escapes and UTF-8 bytes independently of UTF-16 units", () => {
  assert.deepEqual(inspectWrite(target, ""),
    { jsonUtf8Bytes: base, contentUtf16Units: 0, requestBody: "within", fileWrite: "within" });
  assert.deepEqual(inspectWrite(target, '汉🙂"\\\n\t\0'),
    { jsonUtf8Bytes: base + 21, contentUtf16Units: 8, requestBody: "within", fileWrite: "within" });
  assert.equal(inspectWrite(target + "汉", "").jsonUtf8Bytes, base + 3);
  assert.equal(inspectWrite(target, "\ud800").jsonUtf8Bytes, base + 6);
});

test("the exact JSON request limit is inclusive, even when the underlying content is smaller", () => {
  for (const delta of [-1, 0, 1]) {
    const body = inspectWrite(target, "x".repeat(2_097_152 - base + delta));
    assert.equal(body.jsonUtf8Bytes, 2_097_152 + delta);
    assert.equal(body.requestBody, delta > 0 ? "over" : "within");
    assert.equal(body.fileWrite, "within");
  }
  assert.equal(inspectWrite(target, "汉".repeat(700_000)).requestBody, "over");
  assert.equal(inspectWrite(target, "a".repeat(700_000)).requestBody, "within");
  assert.equal(inspectWrite(target, "\n".repeat(1_048_576)).requestBody, "over");
});

test("the file-service UTF-16 limit is independent of, and later than, HTTP admission", () => {
  const exact = "🙂".repeat(2_097_152);
  for (const [content, units, result] of [
    [exact.slice(0, -2) + "a", 4_194_303, "within"],
    [exact, 4_194_304, "within"],
    [exact + "a", 4_194_305, "over"],
  ] as const) {
    const report = inspectWrite(target, content);
    assert.equal(report.contentUtf16Units, units);
    assert.equal(report.fileWrite, result);
    assert.equal(report.requestBody, "over");
  }
});

test("a synthetic attachment's base64 and metadata count even if the run handler ignores it", () => {
  const body = {
    taskId: "fixture", userMessage: "文", userMessageCreatedAt: 0, conversationMode: "normal" as const,
    attachments: [] as const,
  };
  const empty = inspectRunBody(body);
  assert.equal(empty.requestBody, "within");
  assert.equal(empty.jsonUtf8Bytes,
    '{"taskId":"fixture","userMessage":"xxx","userMessageCreatedAt":0,"conversationMode":"normal","attachments":[]}'.length);
  for (const isImage of [true, false]) {
    const mimeType = isImage ? "image/png" : "text/plain";
    const item = {
      fileName: "fixture", mimeType, isImage, size: 1_572_864,
      dataUrl: "data:" + mimeType + ";base64," + "A".repeat(2_097_152),
    };
    const report = inspectRunBody({ ...body, attachments: [item] });
    assert.equal(report.requestBody, "over");
    assert.ok(report.jsonUtf8Bytes > 2_097_152);
    assert.equal(inspectRunBody({ ...body, attachments: [{ ...item, dataUrl: "" }] }).requestBody, "within");
  }
});
