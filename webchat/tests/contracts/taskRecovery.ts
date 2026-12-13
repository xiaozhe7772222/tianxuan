/**
 * Offline comparison only. The first section mirrors the v0.46.0 bridge's lossy
 * projection. The second section is a proposed read contract, NOT an existing API.
 */
import type { WebChatTaskScope } from "../../src/taskEventGate";

interface SessionFrame {
  readonly state: "IDLE" | "RUNNING" | "WAITING_APPROVAL" | "COMPLETED" | "FAILED" | null;
  readonly statusText?: string;
  readonly messages?: readonly unknown[];
  readonly approvals?: readonly unknown[];
}

type Broadcast =
  | { event: "messages_replaced"; data: {
      conversationId: string; conversationMode: "normal"; messages: readonly unknown[];
    } }
  | { event: "chat_task_event"; data: WebChatTaskScope & {
      kind: "completed" | "error" | "waiting_approval"; approvals?: readonly unknown[];
    } };

/** One sequential observer, after the gateway's combine. No timing or delivery guarantees. */
export function legacyBroadcasts(scope: WebChatTaskScope, frames: readonly SessionFrame[]): Broadcast[] {
  const events: Broadcast[] = [];
  let sawRunning = false;
  let waitingSent = false;
  const { conversationId, taskId } = scope;
  for (const frame of frames) {
    const running = frame.state === "RUNNING";
    const waiting = frame.state === "WAITING_APPROVAL";
    // The gateway observes sessionStatuses, not the separate sessionErrors store.
    const error = frame.state === "FAILED" ? frame.statusText ?? null : null;
    if (running) {
      sawRunning = true;
      waitingSent = false;
    }
    events.push({
      event: "messages_replaced",
      data: { conversationId, conversationMode: "normal", messages: frame.messages ?? [] },
    });
    if (waiting) {
      if (!waitingSent) {
        const approvals = frame.approvals ?? [];
        events.push({
          event: "chat_task_event",
          data: { conversationId, taskId, kind: "waiting_approval",
            ...(approvals.length ? { approvals } : {}) },
        });
        waitingSent = true;
      }
    } else if (sawRunning && !running) {
      events.push({
        event: "chat_task_event",
        data: { conversationId, taskId, kind: error === null ? "completed" : "error" },
      });
      break;
    }
  }
  return events;
}

/** Existing in-memory lookup, NOT a cancellation operation or an outcome check. */
export function legacyCancelLookup(records: readonly WebChatTaskScope[], taskId: string) {
  const sessions = new Map(records.map(record => [record.taskId, record.conversationId]));
  const sessionTarget = sessions.get(taskId) ?? null;
  const cancelled = sessions.delete(taskId);
  return { reply: { cancelled }, sessionTarget };
}

/** Compare the two nonblank checks only, for ordinary synthetic text and image URL prefixes. */
export function legacyPromptChecks(text: string, dataUrls: readonly string[]) {
  const hasText = text.trim().length > 0;
  return {
    bridgeInputPresent: hasText || dataUrls.some(url => url.startsWith("data:image/")),
    durableDescriptionPresent: hasText,
  };
}

// Proposal: scope a read to one persistent, server-bound task. No write effects exist here.
const states = [
  "QUEUED", "RUNNING", "WAITING_APPROVAL", "RECOVERING",
  "SUSPENDED", "FAILED", "COMPLETED", "CANCELLED",
] as const;
type TaskStatus = typeof states[number];
type Confirmed = Readonly<{ revision: number; status: TaskStatus }>;
export interface Recovery extends WebChatTaskScope {
  readonly bindingId: string | null;
  readonly unresolvedSince: number | null;
  readonly previous: Confirmed | null;
  readonly ticket: object | null;
}

export type Evidence =
  | { source: "sse" | "session" | "messages" | "approvals" | "run_reply" | "approval_reply"
      | "cancel_reply" | "unverified" | "transport"; body: unknown }
  // The trusted caller, never a field inside body, supplies source, ticket and status.
  | { source: "verified_task_read"; ticket: object; httpStatus: number; body: unknown };

const validId = (id: string): boolean => typeof id === "string" && id.length > 0 && id.length <= 256
  && id.trim() === id && !/[\p{Cc}\p{Cs}]/u.test(id);

function gapTime(at: number): number {
  if (!Number.isSafeInteger(at) || at < 0) throw new RangeError("invalid local gap time");
  return at;
}

export function lost(scope: WebChatTaskScope, bindingId: string | null, at: number): Recovery {
  const { conversationId, taskId } = scope;
  if (!validId(conversationId) || !validId(taskId) || (bindingId !== null && !validId(bindingId))) {
    throw new TypeError("invalid local scope");
  }
  return Object.freeze({
    conversationId, taskId, bindingId, unresolvedSince: gapTime(at), previous: null, ticket: null,
  });
}

/** A watermark is not a current observation when there's a gap. */
export function visibleStatus(state: Recovery): TaskStatus | "UNRESOLVED" {
  return state.unresolvedSince === null && state.previous ? state.previous.status : "UNRESOLVED";
}

export function lostAgain(state: Recovery, at: number): Recovery {
  const status = visibleStatus(state);
  // In the pinned transition table only these two states have no outgoing edges.
  if (status === "COMPLETED" || status === "CANCELLED") return state;
  return Object.freeze({ ...state, unresolvedSince: state.unresolvedSince ?? gapTime(at), ticket: null });
}

/** A new caller-local ticket invalidates every older reply, even for identical IDs. */
export function newRead(state: Recovery): Recovery {
  if (state.unresolvedSince === null || state.bindingId === null) return state;
  return Object.freeze({ ...state, ticket: Object.freeze({}) });
}

const fields = ["version", "conversationId", "taskId", "bindingId", "revision", "status"] as const;

function checkBody(state: Recovery, input: unknown): Confirmed | null {
  // Decoded synthetic JSON objects only. No raw-wire decoder or authentication is implied.
  if (input === null || typeof input !== "object" || Array.isArray(input)
      || Object.keys(input).length !== fields.length || !fields.every(key => Object.hasOwn(input, key))) return null;
  const body = input as Record<string, unknown>;
  if (body.version !== 1 || body.conversationId !== state.conversationId
      || body.taskId !== state.taskId || body.bindingId !== state.bindingId) return null;
  const { revision, status } = body;
  if (typeof revision !== "number" || !Number.isSafeInteger(revision) || revision < 1
      || !states.some(value => value === status)) return null;
  const prior = state.previous;
  if (prior) {
    if (revision < prior.revision || (revision === prior.revision && status !== prior.status)) return null;
    // A gap can hide multiple transitions. No v0.46.0 transition goes back to QUEUED.
    if (prior.status !== "QUEUED" && status === "QUEUED") return null;
  }
  return Object.freeze({ revision, status: status as TaskStatus });
}

/** Pure reduction: the caller must retain the returned state, never reuse an earlier one. */
export function observe(state: Recovery, evidence: Evidence): Recovery {
  if (evidence.source !== "verified_task_read" || !state.ticket || state.ticket !== evidence.ticket
      || state.unresolvedSince === null || state.bindingId === null) return state;
  const confirmed = evidence.httpStatus === 200 ? checkBody(state, evidence.body) : null;
  if (!confirmed) return Object.freeze({ ...state, ticket: null });
  return Object.freeze({ ...state, previous: confirmed, unresolvedSince: null, ticket: null });
}
