import assert from "node:assert/strict";
import test from "node:test";
import { routeTaskEvent } from "../src/taskEventGate.ts";
import { TaskUiState } from "../src/taskUiState.ts";
import {
  legacyBroadcasts,
  legacyCancelLookup,
  legacyPromptChecks,
  lost,
  lostAgain,
  newRead,
  observe,
  visibleStatus,
  type Recovery,
} from "./contracts/taskRecovery.ts";

const scope = Object.freeze({ conversationId: "chat-A", taskId: "web-42" });
const bindingId = "binding-A";
const statuses = [
  "QUEUED", "RUNNING", "WAITING_APPROVAL", "RECOVERING",
  "SUSPENDED", "FAILED", "COMPLETED", "CANCELLED",
] as const;
const gap = () => lost(scope, bindingId, 500);
const probe = () => newRead(gap());
const snapshot = (status: string, revision = 10) => ({ version: 1, ...scope, bindingId, revision, status });
const reply = (state: Recovery, body: unknown, httpStatus = 200, ticket = state.ticket ?? {}) =>
  observe(state, { source: "verified_task_read", ticket, httpStatus, body });

function taskFrames(frames: Parameters<typeof legacyBroadcasts>[1]) {
  return legacyBroadcasts(scope, frames).filter(event => event.event === "chat_task_event");
}

test("legacy: messages precede task hints; subsequent frames stop at the first terminal hint", () => {
  assert.deepEqual(legacyBroadcasts(scope, [
    { state: "RUNNING" }, { state: "COMPLETED", messages: [{ id: "m" }] }, { state: "RUNNING" },
  ]), [
    { event: "messages_replaced", data: { conversationId: "chat-A", conversationMode: "normal", messages: [] } },
    { event: "messages_replaced", data: { conversationId: "chat-A", conversationMode: "normal", messages: [{ id: "m" }] } },
    { event: "chat_task_event", data: { ...scope, kind: "completed" } },
  ]);
});

test("legacy: an observer that missed RUNNING may see no task terminal at all", () => {
  for (const state of [null, "IDLE", "COMPLETED", "FAILED"] as const) {
    assert.deepEqual(taskFrames([{ state, statusText: "detail" }]), []);
  }
  assert.deepEqual(taskFrames([{ state: "WAITING_APPROVAL" }, { state: "COMPLETED" }]),
    [{ event: "chat_task_event", data: { ...scope, kind: "waiting_approval" } }]);
});

test("legacy: RUNNING then IDLE, missing state, FAILED without status or COMPLETED collapse together", () => {
  for (const state of [null, "IDLE", "FAILED", "COMPLETED"] as const) {
    assert.equal(taskFrames([{ state: "RUNNING" }, { state }])[0].data.kind, "completed");
  }
  assert.equal(taskFrames([{ state: "RUNNING" }, { state: "FAILED", statusText: "detail" }])[0].data.kind, "error");
  assert.equal(taskFrames([{ state: "RUNNING" }, { state: "IDLE", statusText: "stopping" }])[0].data.kind, "completed");
});

test("legacy: waiting suppresses retransmission until running; approvals are omitted when empty", () => {
  const approvals = [{ id: "request-1" }];
  assert.deepEqual(taskFrames([
    { state: "RUNNING" }, { state: "WAITING_APPROVAL" },
    { state: "WAITING_APPROVAL", approvals },
    { state: "RUNNING" }, { state: "WAITING_APPROVAL", approvals }, { state: "IDLE" },
  ]).map(frame => frame.data), [
    { ...scope, kind: "waiting_approval" },
    { ...scope, kind: "waiting_approval", approvals },
    { ...scope, kind: "completed" },
  ]);
});

test("legacy: changing only the observer's WebChat task labels the same session history differently", () => {
  const frames = [{ state: "RUNNING" }, { state: "COMPLETED" }] as const;
  const successor = { ...scope, taskId: "web-queued" };
  assert.deepEqual(legacyBroadcasts(scope, frames).at(-1)?.data, { ...scope, kind: "completed" });
  assert.deepEqual(legacyBroadcasts(successor, frames).at(-1)?.data, { ...successor, kind: "completed" });
});

test("legacy: cancel replies say whether a mapping existed, not which durable job stopped", () => {
  assert.deepEqual(legacyCancelLookup([], scope.taskId), { reply: { cancelled: false }, sessionTarget: null });
  assert.deepEqual(legacyCancelLookup([scope, { ...scope, taskId: "another" }], scope.taskId),
    { reply: { cancelled: true }, sessionTarget: "chat-A" });
  assert.deepEqual(legacyCancelLookup([scope, { ...scope, conversationId: "chat-B" }], scope.taskId),
    { reply: { cancelled: true }, sessionTarget: "chat-B" });
});

test("legacy: an image alone satisfies the bridge input check but not durable prompt creation", () => {
  assert.deepEqual(legacyPromptChecks(" ", ["data:image/png;base64,AAAA"]),
    { bridgeInputPresent: true, durableDescriptionPresent: false });
  assert.deepEqual(legacyPromptChecks("", ["data:text/plain;base64,AAAA"]),
    { bridgeInputPresent: false, durableDescriptionPresent: false });
  assert.deepEqual(legacyPromptChecks("message", []),
    { bridgeInputPresent: true, durableDescriptionPresent: true });
});

test("retained client: an exact legacy hint may retire a disconnected UI run, not prove its outcome", () => {
  const tasks = new TaskUiState();
  const original = tasks.begin(scope.conversationId, scope.taskId);
  tasks.markDisconnected(500);
  assert.equal(tasks.finish(original), false);
  assert.equal(tasks.current(scope.conversationId)?.unresolvedSince, 500);
  const [event] = taskFrames([{ state: "RUNNING" }, { state: "IDLE" }]);
  const hint = routeTaskEvent(event.event, JSON.stringify(event.data), tasks.current);
  assert.ok(hint);
  assert.equal(hint.kind, "completed");
  assert.equal(tasks.receive(hint), true);
  assert.equal(tasks.current(scope.conversationId), null);
  // The proposed read contract deliberately refuses the identical observation as proof.
  const state = probe();
  assert.equal(observe(state, { source: "sse", body: event.data }), state);
  assert.equal(visibleStatus(state), "UNRESOLVED");
});

test("retained client: a matched waiting hint can remove the gap marker; it is not an approval", () => {
  const tasks = new TaskUiState();
  tasks.begin(scope.conversationId, scope.taskId);
  tasks.markDisconnected(500);
  const [event] = taskFrames([{ state: "WAITING_APPROVAL", approvals: [{ id: "r" }] }]);
  const hint = routeTaskEvent(event.event, JSON.stringify(event.data), tasks.current);
  assert.ok(hint);
  assert.equal(tasks.receive(hint), true);
  assert.deepEqual(tasks.current(scope.conversationId), { ...scope, renderId: null });
  assert.equal(visibleStatus(observe(probe(), { source: "sse", body: event.data })), "UNRESOLVED");
});

test("proposal: the existing WebChat IDs alone cannot establish a durable binding after a lost reply", () => {
  const state = lost(scope, null, 0);
  assert.equal(newRead(state), state);
  assert.equal(reply(state, snapshot("COMPLETED")), state);
  assert.equal(state.unresolvedSince, 0);
  assert.equal(visibleStatus(state), "UNRESOLVED");
});

test("proposal: reject invalid local identities and clocks instead of implicitly coercing them", () => {
  for (const bad of ["", " A", "A ", "A\nB", "A\u0000", "\ud800", "a".repeat(257)]) {
    for (const key of ["conversationId", "taskId"]) {
      assert.throws(() => lost({ ...scope, [key]: bad }, bindingId, 10), TypeError);
    }
    assert.throws(() => lost(scope, bad, 10), TypeError);
  }
  for (const at of [-1, 0.5, NaN, Infinity, Number.MAX_SAFE_INTEGER + 1]) {
    assert.throws(() => lost(scope, bindingId, at), RangeError);
  }
});

test("proposal: reconnect, all legacy event kinds, chat history and write receipts are never proof", () => {
  const state = probe();
  for (const body of [
    { event: "ping" }, { event: "conversation_created" }, { event: "conversation_deleted" },
    { event: "conversation_updated" }, { event: "workspace_changed" },
    { event: "messages_replaced", messages: [{ content: { status: "success" } }] },
    ...["waiting_approval", "completed", "error"].map(kind => ({ ...scope, kind })),
    snapshot("COMPLETED"),
  ]) assert.equal(observe(state, { source: "sse", body }), state);
  for (const source of ["session", "messages", "approvals", "run_reply", "approval_reply",
    "cancel_reply", "transport", "unverified"] as const) {
    for (const body of [
      { running: false, error: null, waitingApproval: false }, [], [{ id: "r" }],
      { accepted: true, taskId: scope.taskId }, { cancelled: true }, { cancelled: false },
      { taskId: scope.taskId, conversationMode: "normal", conversation: { id: scope.conversationId } },
      { source: "verified_task_read", ...snapshot("COMPLETED") }, snapshot("COMPLETED"),
    ]) assert.equal(observe(state, { source, body }), state);
  }
  assert.equal(visibleStatus(state), "UNRESOLVED");
});

test("proposal: missing, expired, rejected and erroneous HTTP reads stay unresolved and consume the ticket", () => {
  for (const code of [0, 202, 204, 304, 400, 401, 403, 404, 409, 410, 429, 500, 503]) {
    const state = probe();
    const result = reply(state, snapshot("COMPLETED"), code);
    assert.equal(result.ticket, null);
    assert.equal(result.unresolvedSince, 500);
    assert.equal(visibleStatus(result), "UNRESOLVED");
    assert.equal(reply(result, snapshot("COMPLETED"), 200, state.ticket!), result);
  }
});

test("proposal: only the exact six-field record for the same binding may supply fresh evidence", () => {
  const good = snapshot("COMPLETED");
  const bodies: unknown[] = [
    null, false, 1, [], "", "{}", {}, { ...scope, kind: "completed" }, Object.create(good),
    { ...good, version: 2 }, { ...good, conversationId: "chat-B" }, { ...good, taskId: "web-43" },
    { ...good, bindingId: "older-binding" }, { ...good, bindingId: null },
    { ...good, authorized: true }, { ...good, approved: true }, { ...good, operation: "resend" },
    { ...good, cancelled: true }, { ...good, autoResume: true }, { ...good, status: "IDLE" },
    { ...good, status: "UNKNOWN" }, { ...good, status: "completed" },
    ...Object.keys(good).map(key => Object.fromEntries(Object.entries(good).filter(([k]) => k !== key))),
    ...[0, -1, "1", 0.5, null, true, Infinity, NaN, Number.MAX_SAFE_INTEGER + 1]
      .map(revision => ({ ...good, revision })),
  ];
  for (const body of bodies) {
    const result = reply(probe(), body);
    assert.equal(visibleStatus(result), "UNRESOLVED");
    assert.equal(result.previous, null);
    assert.equal(result.ticket, null);
  }
});

test("proposal: all eight durable statuses are distinct observations, none emits a write or a decision", () => {
  for (const status of statuses) {
    const result = reply(probe(), snapshot(status));
    assert.equal(visibleStatus(result), status);
    assert.deepEqual(result, {
      ...scope, bindingId, unresolvedSince: null, ticket: null, previous: { revision: 10, status },
    });
    assert.ok(Object.isFrozen(result) && Object.isFrozen(result.previous));
  }
});

test("proposal: a newer read, a second gap, navigation or a new run invalidates old replies", () => {
  const first = probe();
  const next = newRead(first);
  const gapAgain = lostAgain(next, 700);
  assert.equal(gapAgain.unresolvedSince, 500);
  assert.equal(gapAgain.ticket, null);
  for (const state of [
    next, gapAgain, newRead(gapAgain), probe(),
    newRead(lost({ ...scope, conversationId: "chat-B" }, bindingId, 500)),
    newRead(lost({ ...scope, taskId: "web-43" }, "binding-B", 600)),
  ]) {
    assert.equal(reply(state, snapshot("CANCELLED"), 200, first.ticket!), state);
    assert.equal(visibleStatus(state), "UNRESOLVED");
  }
  assert.equal(reply(gapAgain, snapshot("COMPLETED"), 200, next.ticket!), gapAgain);
  const refreshed = reply(next, snapshot("RUNNING"));
  assert.equal(reply(refreshed, snapshot("CANCELLED", 11), 200, next.ticket!), refreshed);
});

test("proposal: preserve the watermark, never show a pre-gap observation as fresh", () => {
  const known = reply(probe(), snapshot("RUNNING"));
  const interrupted = newRead(lostAgain(known, 900));
  assert.equal(interrupted.unresolvedSince, 900);
  assert.equal(visibleStatus(interrupted), "UNRESOLVED");
  for (const body of [snapshot("COMPLETED", 9), snapshot("CANCELLED", 10), snapshot("RUNNING", 1)]) {
    const result = reply(interrupted, body);
    assert.equal(visibleStatus(result), "UNRESOLVED");
    assert.equal(result.previous, known.previous);
    assert.equal(result.unresolvedSince, 900);
  }
  assert.equal(visibleStatus(reply(interrupted, snapshot("RUNNING", 10))), "RUNNING");
  assert.equal(visibleStatus(reply(interrupted, snapshot("COMPLETED", 11))), "COMPLETED");
});

test("proposal: all 64 status pairs across gaps; FAILED may reopen but COMPLETED/CANCELLED cannot", () => {
  for (const before of statuses) {
    const known = reply(probe(), snapshot(before));
    for (const after of statuses) {
      const refreshed = newRead(lostAgain(known, 900));
      const result = reply(refreshed, snapshot(after, 20));
      if (before === "COMPLETED" || before === "CANCELLED") {
        assert.equal(result, known);
      } else if (before !== "QUEUED" && after === "QUEUED") {
        assert.equal(visibleStatus(result), "UNRESOLVED");
      } else {
        assert.equal(visibleStatus(result), after);
      }
    }
  }
});

test("proposal: a late SSE, cancellation or approval receipt cannot replace a verified observation", () => {
  for (const status of statuses) {
    const known = reply(probe(), snapshot(status));
    for (const source of ["sse", "cancel_reply", "approval_reply", "run_reply"] as const) {
      for (const body of [
        { ...scope, kind: "completed" }, { accepted: true }, { cancelled: true },
        { cancelled: false }, snapshot("CANCELLED", 99),
      ]) {
        assert.equal(observe(known, { source, body }), known);
      }
    }
  }
});

test("proposal: an invalid current response consumes its ticket; recovery needs a new read", () => {
  const first = probe();
  const mismatch = reply(first, { ...snapshot("COMPLETED"), bindingId: "different-binding" });
  assert.equal(visibleStatus(mismatch), "UNRESOLVED");
  assert.equal(mismatch.unresolvedSince, 500);
  assert.equal(reply(mismatch, snapshot("COMPLETED"), 200, first.ticket!), mismatch);
  const fresh = newRead(mismatch);
  assert.notEqual(fresh.ticket, first.ticket);
  assert.equal(visibleStatus(reply(fresh, snapshot("WAITING_APPROVAL"))), "WAITING_APPROVAL");
});
