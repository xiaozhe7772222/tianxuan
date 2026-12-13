// Test-only owner of ONE in-memory ContextPane. No ambient window/document.
import type { ContextPane } from "../../src/components/ContextPane";
import { workspacePreviewController, type WorkspacePreviewEntry } from "../../src/workspacePreview.ts";

type Surface = {
  page: EventTarget;
  document: EventTarget & { readonly hidden: boolean; hasFocus: () => boolean };
  panel: EventTarget;
  contains: (target: EventTarget) => boolean;
};

export function mountPreviewHost(
  directory: string, entries: readonly WorkspacePreviewEntry[], surface: Surface,
  paint: (pane: Parameters<typeof ContextPane>[0] | null) => void,
) {
  const { page, document, panel } = surface;
  const lifetime = new AbortController();
  const { signal } = lifetime;
  let focused = document.hasFocus();
  let retiring = false;
  let current: ReturnType<typeof workspacePreviewController> | null = null;

  const foreground = () => !signal.aborted && !retiring && focused && !document.hidden && document.hasFocus();

  function withdraw() {
    if (!current) return;
    const old = current;
    current = null;
    retiring = true;
    try {
      old.close(); // invalidate row callbacks and reject delayed reads before unmount
      paint(null); // close() alone does not remove a previously painted frame
    } finally {
      retiring = false;
    }
  }

  function enter() {
    if (current || !foreground()) return false;
    const owner = workspacePreviewController(directory, entries, update);
    function update() {
      if (owner !== current) return;
      if (!foreground()) return withdraw();
      const frame = owner.snapshot();
      if (owner !== current) return;
      if (!frame || !foreground()) return withdraw();
      paint(frame.pane);
    }
    current = owner;
    update();
    return current === owner;
  }

  function exit() {
    lifetime.abort();
    withdraw();
  }

  page.addEventListener("blur", event => {
    if (event.target !== page) return;
    focused = false;
    withdraw();
  }, { signal });
  page.addEventListener("focus", event => {
    if (event.target === page) focused = true; // no implicit re-entry
  }, { signal });
  document.addEventListener("visibilitychange", () => {
    if (!foreground()) withdraw();
  }, { signal });
  panel.addEventListener("focusout", event => {
    const next = (event as FocusEvent).relatedTarget;
    if (!next || !surface.contains(next)) withdraw();
  }, { signal });
  page.addEventListener("pagehide", exit, { signal });

  return Object.freeze({ enter, exit });
}
