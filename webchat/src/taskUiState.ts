import type { TaskRefreshHint, WebChatTaskScope } from "./taskEventGate";

export type UnresolvedReason = "cancel_uncertain" | "cancel_requested" | "cancel_missing" | "send_uncertain";

export interface UiRun extends WebChatTaskScope {
  // A waiting run is still known, but must not show the running/cancel UI.
  readonly renderId: string | null;
  // First local uncertainty, not a server execution timestamp.
  readonly unresolvedSince?: number;
  readonly unresolvedReason?: UnresolvedReason;
}

/** One stable store per WebChat view. It owns no credentials or approval data. */
export class TaskUiState {
  private readonly runs = new Map<string, UiRun>();
  private readonly listeners = new Set<() => void>();
  private pendingRead: { conversationId: string } | null = null;

  // Stable function identity for React's useSyncExternalStore and the SSE gate.
  current = (conversationId: string): UiRun | null => this.runs.get(conversationId) ?? null;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  };

  private replace(conversationId: string, run: UiRun | null) {
    this.invalidateApprovals(conversationId);
    if (run) this.runs.set(conversationId, run);
    else this.runs.delete(conversationId);
    this.listeners.forEach((listener) => listener());
  }

  markDisconnected(at: number) {
    // One SSE connection serves all sessions. Change run identity so a response
    // from before the gap cannot resume or finish a run while its state is unknown.
    this.pendingRead = null;
    let changed = false;
    for (const [id, run] of this.runs) {
      if (run.unresolvedSince !== undefined) continue;
      this.runs.set(id, { ...run, renderId: null, unresolvedSince: at });
      changed = true;
    }
    if (changed) this.listeners.forEach((listener) => listener());
  }

  // Replace the exact run before awaiting a write. Stale callbacks cannot retry
  // the write, and a later response cannot overwrite a terminal or a new run.
  markUnconfirmed(run: UiRun, at: number, reason: UnresolvedReason): UiRun | null {
    if (this.current(run.conversationId) !== run) return null;
    const next = { ...run, renderId: null, unresolvedSince: run.unresolvedSince ?? at, unresolvedReason: reason };
    this.replace(run.conversationId, next);
    return next;
  }

  begin(conversationId: string, taskId: string): UiRun {
    const run = { conversationId, taskId, renderId: taskId };
    this.replace(conversationId, run);
    return run;
  }

  acknowledge(run: UiRun, turnId: string | undefined) {
    // A fast terminal or waiting event can arrive before the POST returns.
    // Never put a retired run back and never use a render ID for routing.
    if (turnId && this.current(run.conversationId) === run && run.renderId !== null) {
      this.replace(run.conversationId, { ...run, renderId: turnId });
    }
  }

  receive(hint: TaskRefreshHint): boolean {
    const run = this.current(hint.conversationId);
    if (!run || run.taskId !== hint.taskId) return false;
    // A session-level waiting hint cannot settle an uncertain write.
    if (run.unresolvedReason && hint.action === "refresh_approvals") return false;
    this.replace(run.conversationId,
      hint.action === "refresh_approvals"
        ? { conversationId: run.conversationId, taskId: run.taskId, renderId: null }
        : null);
    return true;
  }

  finish(run: UiRun): boolean {
    if (this.current(run.conversationId) !== run) return false;
    this.replace(run.conversationId, null);
    return true;
  }

  invalidateApprovals(conversationId: string) {
    if (this.pendingRead?.conversationId === conversationId) this.pendingRead = null;
  }

  beginApprovalRead(conversationId: string) {
    // Only the selected conversation loads visible approvals. A new read,
    // approval decision or run transition supersedes the old response.
    const ticket = { conversationId };
    this.pendingRead = ticket;
    return (selectedId: string) => this.pendingRead === ticket && selectedId === conversationId;
  }
}
