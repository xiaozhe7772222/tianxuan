/**
 * Offline comparisons only. No filesystem resolution, execution, permission decision
 * or I/O. Inputs are synthetic data, not untrusted objects from the network.
 */
import type { Attachment, ConversationMode, WorkspaceItem } from "../../src/types";

export const limits = Object.freeze({
  projectNameUtf16Units: 64,
  requestedReadChars: 64_000, // Sent by the UI; not applied by the file handler.
  requestLineOrHeaderLineBytes: 8_192,
  requestAndHeaderBytes: 32_768,
  httpRequestBodyBytes: 2_097_152,
  fileReadBytes: 4_194_304,
  fileWriteUtf16Units: 4_194_304,
  downloadBytes: 67_108_864,
  singleCommandCaptureBytesPerStream: 2_097_152,
});

interface Registration {
  readonly name: string;      // Registered name, not a directory component.
  readonly linuxPath: string; // Guest path, not a host path or a WebChat identifier.
}

type ListingRoot = Readonly<Pick<WorkspaceItem, "name" | "path" | "isDirectory">>;

// WorkspaceManager checks Kotlin Char values, not Unicode code points.
function isProjectName(name: string): boolean {
  if (!name || name === "sdcard" || name.length > limits.projectNameUtf16Units) return false;
  for (let i = 0; i < name.length; i++) {
    if (!/[\p{L}\p{Nd}]/u.test(name[i]) && !(i > 0 && "._-".includes(name[i]))) return false;
  }
  return true;
}

// Conservative subset: don't silently trim, fold separators, or resolve dot components.
// The input is an already-decoded logical path. Never percent-decode it a second time.
function stableSegments(path: string): boolean {
  return path.startsWith("/") && path.trimEnd() === path && !/[\\\p{Cc}\p{Cs}]/u.test(path)
    && path.slice(1).split("/").every(part => part !== "" && part !== "." && part !== "..");
}

/** Compare independent fixture records. "consistent" is not authorization or existence. */
export function inspectIdentity(
  registrations: readonly Registration[],
  root: ListingRoot,
  selectedPath: string,
  operation: string,
) {
  if (!["list", "conversation", "read", "write", "download"].includes(operation)) {
    return "unsupported_operation";
  }
  if (root.isDirectory !== true || !isProjectName(root.name)) return "invalid_root";
  const named = registrations.filter(record => record.name === root.name);
  if (named.length === 0) return "unregistered";
  if (named.length !== 1) return "ambiguous_registration";
  if (named[0].linuxPath !== root.path) return "changed_registration";
  if (!stableSegments(root.path) || !stableSegments(selectedPath)) return "unstable_path";
  const [, base, first, ...rest] = root.path.split("/");
  if (base !== "workspace" || !first) return "guest_path_only";
  if (rest.length > 0) return "nested_root";
  if (first !== root.name) return "alias_mismatch";
  if (selectedPath !== root.path && !selectedPath.startsWith(root.path + "/")) {
    return "different_root";
  }
  if (registrations.some(record => record !== named[0] &&
      (selectedPath === record.linuxPath || selectedPath.startsWith(record.linuxPath + "/")))) {
    return "ambiguous_registration";
  }
  if (selectedPath === root.path && operation !== "list" && operation !== "conversation") {
    return "relative_file_required";
  }
  return "consistent";
}

type Budget = "within" | "over" | "unknown";
const isCount = (n: unknown): n is number => typeof n === "number" && Number.isSafeInteger(n) && n >= 0;

function compare(count: unknown, ceiling: number): Budget {
  return !isCount(count) ? "unknown" : count <= ceiling ? "within" : "over";
}

export function inspectFile(storedBytes: unknown) {
  return {
    read: compare(storedBytes, limits.fileReadBytes),
    download: compare(storedBytes, limits.downloadBytes),
  };
}

// ProcessShellExecutor.readFully retains a prefix per stream. Not a PTY or HTTP limit.
export function inspectSingleCommandCapture(stdoutBytes: unknown, stderrBytes: unknown) {
  return {
    stdout: compare(stdoutBytes, limits.singleCommandCaptureBytesPerStream),
    stderr: compare(stderrBytes, limits.singleCommandCaptureBytesPerStream),
  };
}

// Inputs are ASCII wire-line byte counts excluding CRLF. No header values are needed.
export function inspectHttpHead(requestLineBytes: number, headerLineBytes: readonly number[]) {
  let longest = 0;
  let aggregate = 0;
  for (const count of [requestLineBytes, ...headerLineBytes]) {
    if (!isCount(count)) return { line: "unknown", aggregate: "unknown" } as const;
    longest = Math.max(longest, count);
    aggregate = Math.min(aggregate + count, limits.requestAndHeaderBytes + 1);
  }
  return {
    line: compare(longest, limits.requestLineOrHeaderLineBytes),
    aggregate: compare(aggregate, limits.requestAndHeaderBytes),
  };
}

const utf8Bytes = (text: string) => new TextEncoder().encode(text).byteLength;

/** Synthetic origin-form read only, including its query but no headers or credentials. */
export function fileReadLineBytes(path: string): number {
  const query = new URLSearchParams();
  if (path !== "") query.set("path", path);
  query.set("maxChars", String(limits.requestedReadChars));
  return utf8Bytes("GET /webchat/api/workspaces/file?" + query + " HTTP/1.1");
}

function httpBody(payload: object) {
  const jsonUtf8Bytes = utf8Bytes(JSON.stringify(payload));
  return { jsonUtf8Bytes, requestBody: compare(jsonUtf8Bytes, limits.httpRequestBodyBytes) };
}

export function inspectWrite(path: string, content: string) {
  return {
    ...httpBody({ path, content, append: false }),
    contentUtf16Units: content.length,
    fileWrite: compare(content.length, limits.fileWriteUtf16Units),
  };
}

interface RunEnvelope {
  readonly taskId: string;
  readonly userMessage: string;
  readonly userMessageCreatedAt: number;
  readonly conversationMode: ConversationMode;
  readonly attachments: readonly Attachment[];
}

/** The transport sees all fields, including data URLs and ignored metadata. */
export function inspectRunBody(body: RunEnvelope) {
  return httpBody(body);
}
