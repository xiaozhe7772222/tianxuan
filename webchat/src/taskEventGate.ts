/**
 * Read-only routing gate for the v0.46.0 WebChat chat_task_event SSE family.
 * A hint asks the client to reconcile with the host. It never grants access,
 * confirms tool success, or carries approval details supplied by an event.
 */
export interface WebChatTaskScope {
  readonly conversationId: string;
  readonly taskId: string;
}

export type TaskRefreshHint = WebChatTaskScope & (
  | { readonly action: "refresh_approvals"; readonly kind: "waiting_approval" }
  | { readonly action: "reconcile_run"; readonly kind: "completed" | "error" }
);

// Local decoder budget, not a promise made by Android's HTTP server.
export const MAX_TASK_EVENT_BYTES = 256 * 1024;
const MAX_ID_LENGTH = 256;

function isId(value: unknown): value is string {
  return typeof value === "string"
    && value.length > 0 && value.length <= MAX_ID_LENGTH
    && value.trim() === value && !/[\u0000-\u001f\u007f]/u.test(value);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Recheck immediately before committing a response after an async refresh. */
export function matchesCurrentTask(
  current: WebChatTaskScope | null,
  candidate: WebChatTaskScope,
): boolean {
  return current !== null
    && isId(candidate.conversationId) && isId(candidate.taskId)
    && current.conversationId === candidate.conversationId
    && current.taskId === candidate.taskId;
}

// JSON.parse silently collapses duplicate names, including escaped spellings.
// On a parsed, nonempty root object, count members without inspecting nested
// approval data. A different count means an ambiguous routing envelope.
function rootMemberCount(raw: string): number {
  let depth = 0;
  let count = 1;
  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i];
    if (ch === '"') {
      for (i++; i < raw.length && raw[i] !== '"'; i++) {
        if (raw[i] === "\\") i++;
      }
    } else if (ch === "{" || ch === "[") {
      depth++;
    } else if (ch === "}" || ch === "]") {
      depth--;
    } else if (ch === "," && depth === 1) {
      count++;
    }
  }
  return count;
}

/** Supply MessageEvent.data before JSON.parse; return null to leave UI untouched. */
export function routeTaskEvent(
  eventName: string,
  raw: unknown,
  current: WebChatTaskScope | null | ((conversationId: string) => WebChatTaskScope | null),
): TaskRefreshHint | null {
  if (eventName !== "chat_task_event" || !current || typeof raw !== "string"
      || raw.length > MAX_TASK_EVENT_BYTES
      || new TextEncoder().encode(raw).byteLength > MAX_TASK_EVENT_BYTES) {
    return null;
  }

  let event: unknown;
  try {
    event = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!isRecord(event)) return null;

  const keys = Object.keys(event);
  if (keys.length !== rootMemberCount(raw)
      || !Object.hasOwn(event, "conversationId")
      || !Object.hasOwn(event, "taskId")
      || !Object.hasOwn(event, "kind")) return null;

  const { conversationId, taskId, kind } = event;
  if (!isId(conversationId) || !isId(taskId)) return null;
  const scope = { conversationId, taskId };
  // A background event can retire its own known run, never the visible run
  // of a different conversation. Do not create a scope from the wire.
  const expected = typeof current === "function" ? current(conversationId) : current;
  if (!matchesCurrentTask(expected, scope)) return null;

  const hasApprovals = Object.hasOwn(event, "approvals");
  if (keys.length !== (hasApprovals ? 4 : 3)) return null;
  if (kind === "waiting_approval") {
    // Kotlin omits approvals when empty. In either case, use the host's
    // pending list, never a decision or an argument string from the stream.
    if (hasApprovals && !Array.isArray(event.approvals)) return null;
    return { ...scope, action: "refresh_approvals", kind };
  }
  if ((kind === "completed" || kind === "error") && !hasApprovals) {
    return { ...scope, action: "reconcile_run", kind };
  }
  return null;
}
