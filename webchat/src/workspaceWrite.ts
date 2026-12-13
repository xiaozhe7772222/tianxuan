// These are independent v0.46.0 limits for PUT /workspaces/file only.
// Do not apply them to GET, downloads, command output or chat submissions.
export const PUT_BODY_BYTES = 2 * 1024 * 1024;
export const FILE_CONTENT_UTF16_UNITS = 4 * 1024 * 1024;

export interface WorkspaceWriteUsage {
  readonly jsonUtf8Bytes: number | null;
  readonly contentUtf16Units: number;
  /** Zero-based UTF-16 offset, not a code point or grapheme count. */
  readonly unpairedSurrogateAt: number | null;
  readonly allowed: boolean;
}

export function prepareWorkspaceWrite(path: string, content: string) {
  // Pass this same envelope to request(). Count field names, escaped strings,
  // the path and append flag using the transport's actual JSON serialization.
  const body = { path, content, append: false } as const;
  const contentUtf16Units = content.length;
  // JSON escapes a lone surrogate, but the old host can replace it when writing UTF-8.
  // In Unicode mode a valid pair is one scalar and does not match category Cs.
  const unpaired = content.search(/\p{Cs}/u);
  let jsonUtf8Bytes: number | null = null;
  try {
    jsonUtf8Bytes = new TextEncoder().encode(JSON.stringify(body)).byteLength;
  } catch {
    // Preserve the editor text if serialization or encoding is unavailable.
  }
  const usage: WorkspaceWriteUsage = {
    jsonUtf8Bytes,
    contentUtf16Units,
    unpairedSurrogateAt: unpaired < 0 ? null : unpaired,
    allowed: unpaired < 0 && jsonUtf8Bytes !== null && jsonUtf8Bytes <= PUT_BODY_BYTES
      && contentUtf16Units <= FILE_CONTENT_UTF16_UNITS,
  };
  return { body, usage };
}
