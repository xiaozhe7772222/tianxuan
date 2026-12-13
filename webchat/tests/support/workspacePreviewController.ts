// In-memory driver for a separate ContextPane. No App, transport or writable port.
import type { ContextPane } from "../../src/components/ContextPane";
import { readonlyPreview, type PreviewEntry } from "../contracts/workspacePreview.ts";

type Pane = Parameters<typeof ContextPane>[0];
type Entry = Readonly<{
  row: PreviewEntry["row"];
  acquire: (signal: AbortSignal) => ReturnType<PreviewEntry["acquire"]>;
}>;

export function workspacePreviewController(
  directory: string, entries: readonly Entry[], changed: () => void = () => {},
) {
  let pending: AbortController | null = null;
  let revision = Symbol(); // pending can return to null; old row callbacks must not revive.
  const slots = entries.map(({ row, acquire }) => ({
    row: Object.freeze({ ...row }),
    acquire: () => {
      if (!pending) throw new Error("No pending preview");
      return acquire(pending.signal);
    },
  }));

  function bind() {
    const session = readonlyPreview(directory, slots);
    const files = new Set(session.snapshot().pane.workspaceItems.filter(
      row => row.childStatus === "ready" && row.isDirectory === false,
    ));
    return { session, files };
  }
  let current: ReturnType<typeof bind> | null = bind();

  function snapshot() {
    if (!current) return null;
    const owner = current;
    const { kind, caption, pane } = owner.session.snapshot();
    const request = pending;
    const rendered = revision;

    async function select(row: Entry["row"]) {
      if (current !== owner || rendered !== revision || !owner.files.has(row)) return;
      revision = Symbol();
      const previous = pending;
      const next = new AbortController();
      pending = next;
      // Install the new choice before any synchronous abort listener can run.
      const result = pane.onWorkspaceItem(row);
      previous?.abort();
      if (pending === next && owner.session.snapshot().kind === "opening") changed();
      await result;
      if (pending !== next) return;
      revision = Symbol();
      pending = null;
      changed();
    }

    function cancel() {
      if (!request || pending !== request || current !== owner || owner.session.snapshot().kind !== "opening") {
        return false;
      }
      pending = null;
      owner.session.close();
      const fresh = bind();
      current = fresh;
      request.abort(); // advisory; stale results must not rely on the driver cooperating
      if (current === fresh && !pending) changed();
      return true;
    }

    const workspacePreview = pane.workspaceFileIssue
      ? { issue: pane.workspaceFileIssue }
      : { caption, text: kind === "opened" ? pane.workspaceContent : null };
    return {
      kind, cancel: kind === "opening" && request ? cancel : null,
      pane: {
        ...pane, workspacePreview, onWorkspaceItem: select,
        workspaceContent: "", workspaceFileIssue: "", // never seed the editable fallback
      } satisfies Pane,
    };
  }

  function close() {
    if (!current) return;
    const previous = pending;
    pending = null;
    current.session.close();
    current = null;
    slots.length = 0;
    previous?.abort();
  }

  return Object.freeze({ snapshot, close });
}
