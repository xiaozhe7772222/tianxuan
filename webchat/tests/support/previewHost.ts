// Test-only EventTargets. No actual browser, document, or user workspace.
import type { mountPreviewHost } from "../../src/components/SafeWorkspacePreview";

export function previewSurfaceEvents() {
  const page = Object.assign(new EventTarget(), { Node: EventTarget });
  let focused = true;
  const document = Object.assign(new EventTarget(), {
    defaultView: page, hidden: false, hasFocus: () => focused, activeElement: null as EventTarget | null,
  });
  const inside = new EventTarget();
  const focusCalls: boolean[] = [];
  const trigger = Object.assign(new EventTarget(), {
    isConnected: true,
    focus(options?: FocusOptions) {
      focusCalls.push(options?.preventScroll === true);
      document.activeElement = trigger;
    },
  });
  const panel = Object.assign(new EventTarget(), { ownerDocument: document, contains });
  function contains(target: EventTarget): boolean { return target === inside || target === panel || target === trigger; }
  return {
    surface: { page, document, panel, contains } satisfies Parameters<typeof mountPreviewHost>[2],
    inside, trigger, focusCalls,
    focus(value: boolean) {
      focused = value;
      page.dispatchEvent(new Event(value ? "focus" : "blur"));
    },
    hide(hidden: boolean) {
      document.hidden = hidden;
      document.dispatchEvent(new Event("visibilitychange"));
    },
    leave(relatedTarget: EventTarget | null) {
      panel.dispatchEvent(Object.assign(new Event("focusout"), { relatedTarget }));
    },
  };
}
