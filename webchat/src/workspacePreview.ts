import type { WorkspaceListItem } from "./workspaceChildren";

// In-process capabilities, not JSON. Only an injected trusted reader can verify
// that a receipt is its own, still current, and backed by strictly decoded bytes.
export type WorkspacePreviewReceipt = Readonly<{ kind: "checked" | "unverified-utf8" | "read-limit" }>;
export interface WorkspacePreviewReader {
  readonly open: () => WorkspacePreviewReceipt;
  // Pure, synchronous, in-memory check. Return null for unknown or stale receipts.
  readonly editorText: (receipt: unknown) => string | null;
}
export type WorkspacePreviewAccess = Readonly<
  { kind: "denied" | "unsupported" } | { kind: "reader"; reader: WorkspacePreviewReader }
>;
export interface WorkspacePreviewEntry {
  readonly row: WorkspaceListItem;
  readonly acquire: (signal: AbortSignal) => Promise<WorkspacePreviewAccess>;
}

const issues = {
  denied: "没有读取权限，未打开文件。",
  invalid: "原文未通过 UTF-8 严格校验，未打开文件。",
  nonText: "内容含空字符（NUL），无法作为文本预览。",
  unsupported: "当前入口暂不支持经过验证的只读预览。",
  tooLarge: "文件超过只读预览的大小限制，未打开文件。",
  stale: "这次读取已失效，请重新选择文件。",
  failed: "暂时无法打开文件，请重新选择。",
} as const;
type View = { kind: "idle" | "opening" | keyof typeof issues }
  | { kind: "opened"; name: string; reader: WorkspacePreviewReader; receipt: WorkspacePreviewReceipt };
const noop = () => {};

/** For one independent read-only panel. Callers supply reviewed rows and a
 * trusted acquisition function, not raw directory entries or server payloads.
 * Read snapshot() again on changed(). Cancellation only withdraws local interest.
 */
export function workspacePreviewController(
  directory: string, entries: readonly WorkspacePreviewEntry[], changed: () => void = noop,
) {
  const slots = entries.map(({ row, acquire }) => ({ row: Object.freeze({ ...row }), acquire }));
  let view: View = { kind: "idle" };
  let pending: AbortController | null = null;
  let revision = Symbol(); // pending can return to null; old callbacks must not revive
  let closed = false;

  async function select(rendered: symbol, row: WorkspaceListItem) {
    if (closed || rendered !== revision) return;
    const slot = slots.find(entry => entry.row === row);
    if (!slot || row.childStatus !== "ready" || row.isDirectory !== false) return;

    const previous = pending;
    const request = new AbortController();
    revision = Symbol();
    pending = request;
    view = { kind: "opening" };
    previous?.abort(); // prior callbacks are already invalid, even during synchronous abort
    if (pending !== request) return;
    changed();
    if (pending !== request) return; // the owner may have dismissed the opening
    try {
      const access = await slot.acquire(request.signal);
      if (pending !== request) return;
      if (access?.kind === "denied") { view = { kind: "denied" }; return; }
      if (access?.kind !== "reader") { view = { kind: "unsupported" }; return; }
      const { reader } = access;
      const receipt = reader.open();
      if (pending !== request) return;
      if (receipt?.kind === "unverified-utf8") view = { kind: "invalid" };
      else if (receipt?.kind === "read-limit") view = { kind: "tooLarge" };
      else if (receipt?.kind === "checked") view = { kind: "opened", name: row.name, reader, receipt };
      else view = { kind: "unsupported" };
    } catch {
      if (pending === request) view = { kind: "failed" };
    } finally {
      if (pending === request) {
        revision = Symbol();
        pending = null;
        changed();
      }
    }
  }

  function cancel(request: AbortController) {
    if (pending !== request || view.kind !== "opening") return false;
    const idle = Symbol();
    revision = idle;
    pending = null;
    view = { kind: "idle" };
    for (const slot of slots) slot.row = Object.freeze({ ...slot.row });
    request.abort();
    if (!closed && revision === idle) changed();
    return true;
  }

  function snapshot() {
    if (closed) return null;
    let text: string | null = null;
    if (view.kind === "opened") {
      const opened = view;
      try {
        const verified = opened.reader.editorText(opened.receipt);
        if (typeof verified === "string") text = verified;
      } catch { /* no fallback to unverified text or exception details */ }
      if (closed) return null;
      if (opened !== view) text = null; // never display across a synchronous selection change
      else if (text === null || text.includes("\0")) {
        // U+0000 is valid UTF-8 but not displayable under the Dart preview policy.
        // Retire the whole opening, including on a later local recheck.
        revision = Symbol();
        view = { kind: text === null ? "stale" : "nonText" };
        text = null;
      }
    }
    const rendered = revision;
    const request = pending;
    const kind = view.kind;
    const caption = view.kind === "idle" ? "只读预览：请选择文件。"
      : view.kind === "opening" ? "正在打开只读预览。"
      : view.kind === "opened"
        ? "只读预览：" + view.name + (text === "" ? "（空文件）" : "") + "。不可编辑、保存或下载。"
        : "";
    const workspacePreview = kind === "idle" || kind === "opening" || kind === "opened"
      ? { caption, text } : { issue: issues[kind] };
    return {
      kind, cancel: kind === "opening" && request ? () => cancel(request) : null,
      pane: {
        workspacePreview, workspacePath: directory, workspaceItems: slots.map(slot => slot.row),
        workspaceListIssue: "", workspaceFileIssue: "", workspaceFilePath: null,
        workspaceTargetLost: false, workspaceProjectContext: null,
        workspaceContent: "", workspaceDirty: false, workspaceWriteUsage: null,
        workspaceSaveStatus: "idle" as const,
        onWorkspaceItem: (row: WorkspaceListItem) => select(rendered, row),
        onOpenConversations: noop, onWorkspacePath: noop, onWorkspaceRefresh: noop,
        onWorkspaceContent: noop, onWorkspaceSave: noop,
      },
    };
  }

  function close() {
    if (closed) return;
    closed = true;
    const previous = pending;
    pending = null;
    slots.length = 0;
    view = { kind: "idle" };
    previous?.abort();
  }
  return Object.freeze({ snapshot, close });
}
