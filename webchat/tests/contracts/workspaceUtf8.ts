/**
 * Offline host-side contract for ONE synthetic byte buffer. No wire fields,
 * file paths, browser byte recovery, real writes or authorization decisions.
 * "staged" changes only this fixture's private copy.
 */
import type { limits as fixtureLimits } from "./workspaceBoundary";

type Bounds = Pick<typeof fixtureLimits, "fileReadBytes" | "fileWriteUtf16Units">;
type SourceIssue = "read-limit" | "unverified-utf8";
type Read = Readonly<{ kind: "checked" } | { kind: SourceIssue }>;
type Stage = SourceIssue | "unverified-read" | "changed" | "invalid-draft"
  | "write-limit" | "cannot-reopen" | "staged";

function copy(input: Uint8Array): Uint8Array {
  if (!(input instanceof Uint8Array)) throw new TypeError("synthetic bytes required");
  return new Uint8Array(input); // Buffer.slice() would retain an external alias.
}

export function syntheticUtf8File(input: Uint8Array, bounds: Bounds) {
  const { fileReadBytes, fileWriteUtf16Units } = bounds;
  let bytes = copy(input);
  let generation = Symbol();
  let stages = 0;
  const reads = new WeakMap<object, { generation: symbol; text: string }>();

  function decode(): { text: string } | { issue: SourceIssue } {
    if (bytes.byteLength > fileReadBytes) return { issue: "read-limit" };
    try {
      // ignoreBOM means DO NOT consume the first U+FEFF as metadata.
      const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
      if (decoder.fatal && decoder.ignoreBOM) return { text: decoder.decode(bytes) };
    } catch {
      // No fallback to replacement decoding. A failed check is not editable.
    }
    return { issue: "unverified-utf8" };
  }

  function open(): Read {
    const source = decode();
    if ("issue" in source) return Object.freeze({ kind: source.issue });
    const ticket = Object.freeze({ kind: "checked" } as const);
    reads.set(ticket, { generation, text: source.text });
    return ticket;
  }

  // A body that says "checked" is not evidence. Only this mock issued the object.
  const lookup = (ticket: unknown) =>
    ticket !== null && typeof ticket === "object" ? reads.get(ticket) : undefined;

  function editorText(ticket: unknown): string | null {
    const read = lookup(ticket);
    return read?.generation === generation ? read.text : null;
  }

  function stage(ticket: unknown, draft: unknown): Stage {
    const read = lookup(ticket);
    if (!read) return "unverified-read";
    const source = decode();
    if ("issue" in source) return source.issue;
    if (read.generation !== generation || source.text !== read.text) return "changed";
    if (typeof draft !== "string" || /\p{Cs}/u.test(draft)) return "invalid-draft";
    if (draft.length > fileWriteUtf16Units) return "write-limit";
    const next = new TextEncoder().encode(draft);
    // Mirror the native document's ability to reopen, not the HTTP envelope limit.
    if (next.byteLength > fileReadBytes) return "cannot-reopen";
    bytes = next;
    generation = Symbol();
    stages++;
    return "staged";
  }

  return Object.freeze({
    boundary: Object.freeze({ open, editorText, stage }),
    // Test driver only. Neither raw bytes nor a mutation hook are editor payloads.
    fixture: Object.freeze({
      replace(source: Uint8Array) { bytes = copy(source); generation = Symbol(); },
      bytes: () => copy(bytes),
      stages: () => stages,
    }),
  });
}
