/**
 * Optional, tests-only projection for an isolated ContextPane. Entries are
 * already-reviewed synthetic child rows; there is no file/path resolver here.
 * Do not spread these props over an active editor or treat them as wire data.
 */
import type { WorkspaceListItem } from "../../src/workspaceChildren";
import type { syntheticUtf8File } from "./workspaceUtf8";

type Reader = Pick<ReturnType<typeof syntheticUtf8File>["boundary"], "open" | "editorText">;
type Access = { kind: "denied" | "unsupported" } | { kind: "reader"; reader: Reader };
export type PreviewEntry = Readonly<{
  row: WorkspaceListItem;
  acquire: () => Promise<Access>; // trusted test driver, not a content payload
}>;

const issues = {
  denied: "没有读取权限，未打开文件。",
  invalid: "原文未通过 UTF-8 严格校验，未打开文件。",
  unsupported: "当前入口暂不支持经过验证的只读预览。",
  tooLarge: "文件超过只读预览的大小限制，未打开文件。",
  stale: "这次读取已失效，请重新选择文件。",
  failed: "暂时无法打开文件，请重新选择。",
} as const;
type View = { kind: "idle" | "opening" | keyof typeof issues }
  | { kind: "opened"; name: string; reader: Reader; ticket: ReturnType<Reader["open"]> };
const noop = () => {};

export function readonlyPreview(directory: string, entries: readonly PreviewEntry[]) {
  const slots = entries.map(({ row, acquire }) => ({ row: Object.freeze({ ...row }), acquire }));
  let view: View = { kind: "idle" };
  let pending: symbol | null = null;
  let closed = false;

  async function select(row: WorkspaceListItem) {
    const slot = slots.find(entry => entry.row === row);
    if (closed || !slot || row.isDirectory !== false || row.childStatus !== "ready") return;
    const choice = Symbol();
    pending = choice;
    view = { kind: "opening" }; // never display the previous file under a new choice
    try {
      const access = await slot.acquire();
      if (pending !== choice) return;
      if (access?.kind === "denied") { view = { kind: "denied" }; return; }
      if (access?.kind !== "reader") { view = { kind: "unsupported" }; return; }
      const { reader } = access;
      const ticket = reader.open();
      if (pending !== choice) return;
      if (ticket.kind === "unverified-utf8") view = { kind: "invalid" };
      else if (ticket.kind === "read-limit") view = { kind: "tooLarge" };
      else if (ticket.kind === "checked") view = { kind: "opened", name: row.name, reader, ticket };
      else view = { kind: "unsupported" };
    } catch {
      if (pending === choice) view = { kind: "failed" };
    } finally {
      if (pending === choice) pending = null;
    }
  }

  function snapshot() {
    // editorText checks an existing handle in memory; rendering never calls open.
    const text = view.kind === "opened" ? view.reader.editorText(view.ticket) : null;
    const kind = view.kind === "opened" && text === null ? "stale" : view.kind;
    const caption = kind === "idle" ? "只读预览：请选择文件。"
      : kind === "opening" ? "正在打开只读预览。"
      : kind === "opened" && view.kind === "opened"
        ? "只读预览：" + view.name + (text === "" ? "（空文件）" : "") + "。不可编辑、保存或下载。"
        : "";
    return {
      kind, caption,
      pane: {
        workspacePath: directory, workspaceItems: slots.map(slot => slot.row), workspaceListIssue: "",
        // A non-null path enables the real editor and its download URL. Do not
        // invent one or use a false target-loss warning to disable the controls.
        workspaceFilePath: null, workspaceTargetLost: false, workspaceProjectContext: null,
        workspaceContent: text ?? "", workspaceDirty: false, workspaceWriteUsage: null,
        workspaceFileIssue: kind === "idle" || kind === "opening" || kind === "opened" ? "" : issues[kind],
        workspaceSaveStatus: "idle" as const,
        onOpenConversations: noop, onWorkspacePath: noop, onWorkspaceRefresh: noop,
        onWorkspaceItem: select, onWorkspaceContent: noop, onWorkspaceSave: noop,
      },
    };
  }

  function close() {
    closed = true;
    pending = null;
    slots.length = 0;
    view = { kind: "idle" };
  }
  return Object.freeze({ snapshot, close });
}
