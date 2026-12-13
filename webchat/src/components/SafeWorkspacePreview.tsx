import { Component, createRef, type KeyboardEvent as ReactKeyboardEvent } from "react";
import "./SafeWorkspacePreview.css";
import { ContextPane } from "./ContextPane";
import { reviewWorkspaceChildren } from "../workspaceChildren";
import { WORKSPACE_ROOT } from "../workspaceRoots";
import { workspacePreviewController, type WorkspacePreviewEntry } from "../workspacePreview";

export interface SafeWorkspacePreviewProps {
  readonly directory: string;
  readonly entries: readonly WorkspacePreviewEntry[];
}

type Pane = Parameters<typeof ContextPane>[0];

type Surface = {
  page: EventTarget;
  document: EventTarget & { readonly hidden: boolean; hasFocus: () => boolean };
  panel: EventTarget;
  contains: (target: EventTarget) => boolean;
};

// Check only the supplied metadata. A ready status from another listing
// cannot authorize selection here; never promote a previously rejected row.
function entriesForDirectory(directory: string, entries: readonly WorkspacePreviewEntry[]) {
  if (!directory || directory === WORKSPACE_ROOT) return null;
  const supplied = entries.map(({ row, acquire }) => ({ row: Object.freeze({ ...row }), acquire }));
  const checked = reviewWorkspaceChildren(directory, supplied.map(entry => entry.row));
  const mismatch = supplied.some(({ row }, index) =>
    row.childStatus === "ready" && checked[index].childStatus !== "ready");
  return mismatch ? null : supplied;
}

export function mountPreviewHost(
  directory: string, entries: readonly WorkspacePreviewEntry[], surface: Surface,
  paint: (pane: Pane | null) => void,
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
    let revision = Symbol();
    const bound = entriesForDirectory(directory, entries);
    const owner = workspacePreviewController(directory, bound ?? [], update);
    function update(rechecked = false) {
      if (owner !== current) return;
      if (!foreground()) return withdraw();
      // snapshot() checks the existing receipt in memory. No acquire/open here.
      const shown = Symbol();
      revision = shown;
      const frame = owner.snapshot();
      if (owner !== current || shown !== revision) return;
      if (!frame || !foreground()) return withdraw();
      if (!bound) return paint({
        ...frame.pane,
        workspaceListIssue: "无法核对当前目录的文件列表。请退出预览后重新选择目录。",
        workspacePreview: { caption: "只读预览已暂停。", text: null },
      });
      const preview = frame.pane.workspacePreview;
      if (frame.kind !== "opened" || typeof preview.text !== "string") return paint(frame.pane);
      paint({
        ...frame.pane,
        workspacePreview: rechecked
          ? { caption: preview.caption + "已复核本地回执，未重新读取文件。", text: preview.text }
          : preview,
        onWorkspacePreviewRecheck: () => {
          if (owner === current && shown === revision) update(true);
        },
      });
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

type Frame = SafeWorkspacePreviewProps & { pane: Pane };
type PreviewState = { frame: Frame | null };

function sameSource(a: SafeWorkspacePreviewProps, b: SafeWorkspacePreviewProps) {
  return a.directory === b.directory && a.entries === b.entries;
}

/** An independent surface, never an overlay on an existing editing session. */
export default class SafeWorkspacePreview extends Component<SafeWorkspacePreviewProps, PreviewState> {
  state: PreviewState = { frame: null };
  private readonly panel = createRef<HTMLElement>();
  private readonly trigger = createRef<HTMLButtonElement>();
  private owner: ReturnType<typeof mountPreviewHost> | null = null;

  private detach() {
    const old = this.owner;
    this.owner = null;
    old?.exit();
  }

  componentDidUpdate(previous: SafeWorkspacePreviewProps) {
    if (sameSource(previous, this.props)) return;
    this.detach();
    this.setState({ frame: null });
  }

  componentWillUnmount() {
    this.detach();
  }

  private enter() {
    const panel = this.panel.current;
    const page = panel?.ownerDocument.defaultView;
    if (!panel || !page || this.owner) return;
    const { directory, entries } = this.props;
    const host = mountPreviewHost(directory, entries, {
      panel, page, document: panel.ownerDocument,
      contains: target => target instanceof page.Node && panel.contains(target),
    }, pane => {
      if (host !== this.owner) return;
      if (!pane) this.detach();
      this.setState({ frame: pane ? { directory, entries, pane } : null });
    });
    this.owner = host;
    if (!host.enter()) this.detach();
  }

  private exitOnEscape(event: ReactKeyboardEvent<HTMLElement>) {
    const panel = this.panel.current;
    const owner = this.owner;
    if (!panel || !owner || event.currentTarget !== panel || event.key !== "Escape" ||
        event.repeat || event.defaultPrevented || event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229 ||
        event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const doc = panel.ownerDocument;
    const prior = doc.activeElement;
    if (!prior || prior !== event.target || !panel.contains(prior) || doc.hidden || !doc.hasFocus()) return;

    event.preventDefault();
    event.stopPropagation();
    owner.exit();
    // An abort handler or a user action may already have moved focus elsewhere.
    const trigger = this.trigger.current;
    if (trigger && trigger !== prior && trigger.isConnected && this.panel.current === panel &&
        panel.contains(trigger) && !doc.hidden && doc.hasFocus() && doc.activeElement === prior) {
      trigger.focus({ preventScroll: true });
    }
  }

  render() {
    const source = this.props;
    const rendered = this.state;
    // Hide stale text during render, before componentDidUpdate retires the owner.
    const frame = rendered.frame && sameSource(rendered.frame, source) ? rendered.frame : null;
    return (
      <section
        ref={this.panel}
        className="safe-workspace-preview"
        aria-label="工作区只读预览"
        onKeyDown={frame ? event => {
          if (this.state === rendered && sameSource(source, this.props)) this.exitOnEscape(event);
        } : undefined}
      >
        <div className="preview-heading">
          <h2>工作区只读预览</h2>
          <button
            ref={this.trigger}
            type="button"
            className="quiet-button"
            aria-expanded={Boolean(frame)}
            aria-controls={frame ? "workspace-panel" : undefined}
            aria-keyshortcuts={frame ? "Escape" : undefined}
            onClick={() => {
              if (this.state !== rendered || !sameSource(source, this.props)) return;
              if (frame) this.owner?.exit();
              else this.enter();
            }}
          >{frame ? "退出只读预览" : "进入只读预览"}{frame && <kbd aria-hidden="true">Esc</kbd>}</button>
        </div>
        {frame && <ContextPane {...frame.pane} />}
      </section>
    );
  }
}
