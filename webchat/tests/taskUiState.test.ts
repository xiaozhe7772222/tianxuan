import test from "node:test";
import assert from "node:assert/strict";
import { routeTaskEvent } from "../src/taskEventGate.ts";
import { TaskUiState } from "../src/taskUiState.ts";

function notify(
  tasks: TaskUiState, conversationId: string, taskId: string, kind: string,
  extra: object = {},
) {
  const raw = JSON.stringify({ conversationId, taskId, kind, ...extra });
  const hint = routeTaskEvent("chat_task_event", raw, tasks.current);
  return hint && tasks.receive(hint) ? hint : null;
}

test("a background completion cannot disturb the visible run or its approval read", () => {
  const state = new TaskUiState();
  state.begin("A", "same-id");
  const visible = state.begin("B", "same-id");
  const valid = state.beginApprovalRead("B");
  assert.equal(notify(state, "A", "same-id", "completed")?.action, "reconcile_run");
  assert.equal(state.current("A"), null);
  assert.equal(state.current("B"), visible);
  assert.equal(valid("B"), true);
});

test("terminal before POST response cannot resurrect a completed or errored run", () => {
  for (const kind of ["completed", "error"]) {
    const state = new TaskUiState();
    const outgoing = state.begin("A", "task");
    const read = state.beginApprovalRead("A");
    assert.equal(notify(state, "A", "task", kind)?.kind, kind);
    state.acknowledge(outgoing, "turn");
    assert.equal(state.current("A"), null);
    assert.equal(read("A"), false);
    assert.equal(notify(state, "A", "task", "waiting_approval"), null);
  }
});

test("waiting before POST response hides cancel but retains identity until terminal", () => {
  const state = new TaskUiState();
  const outgoing = state.begin("A", "task");
  const hint = notify(state, "A", "task", "waiting_approval", {
    approvals: [{ approved: true, argumentsJson: "synthetic" }],
  });
  assert.deepEqual(hint, {
    conversationId: "A", taskId: "task", kind: "waiting_approval", action: "refresh_approvals",
  });
  state.acknowledge(outgoing, "late");
  assert.deepEqual(state.current("A"), { conversationId: "A", taskId: "task", renderId: null });
  const pending = state.beginApprovalRead("A");
  notify(state, "A", "task", "completed");
  assert.equal(pending("A"), false);
  assert.equal(state.current("A"), null);
});

test("only a known conversation and exact run may change the task store", () => {
  const state = new TaskUiState();
  const run = state.begin("A", "real");
  let changes = 0;
  const unsubscribe = state.subscribe(() => { changes++; });
  assert.equal(notify(state, "B", "real", "error"), null);
  assert.equal(notify(state, "A", "old", "completed"), null);
  assert.equal(notify(state, "A", "real", "cancelled"), null);
  assert.equal(notify(state, "A", "real", "waiting_approval", { approvals: {} }), null);
  assert.equal(state.current("A"), run);
  assert.equal(changes, 0);
  assert.equal(notify(state, "A", "real", "waiting_approval")?.action, "refresh_approvals");
  assert.equal(changes, 1);
  unsubscribe();
  notify(state, "A", "real", "error");
  assert.equal(changes, 1);
});

test("render IDs never replace the task ID in matching", () => {
  const state = new TaskUiState();
  const run = state.begin("A", "task");
  state.acknowledge(run, "turn");
  assert.equal(state.current("A")?.renderId, "turn");
  assert.equal(state.current("A")?.taskId, "task");
  assert.equal(notify(state, "A", "turn", "completed"), null);
  assert.equal(notify(state, "A", "task", "completed")?.kind, "completed");
  assert.equal(state.current("A"), null);
});

test("an older cancel or failed send cannot end a newer run", () => {
  const state = new TaskUiState();
  const first = state.begin("A", "first");
  const second = state.begin("A", "second");
  state.acknowledge(first, "late");
  assert.equal(state.finish(first), false);
  assert.equal(state.current("A"), second);
  assert.equal(state.finish(second), true);
  assert.equal(state.current("A"), null);
});

test("only the latest selected approval read can update visible cards", () => {
  const state = new TaskUiState();
  const old = state.beginApprovalRead("A");
  assert.equal(old("B"), false);
  const next = state.beginApprovalRead("A");
  assert.equal(old("A"), false);
  assert.equal(next("A"), true);
  const other = state.beginApprovalRead("B");
  assert.equal(next("A"), false);
  state.invalidateApprovals("A");
  assert.equal(other("B"), true);
  state.invalidateApprovals("B");
  assert.equal(other("B"), false);
});

test("resuming an approved task invalidates a slow pending-list response", () => {
  const state = new TaskUiState();
  state.begin("A", "task");
  notify(state, "A", "task", "waiting_approval");
  const pending = state.beginApprovalRead("A");
  const resumed = state.begin("A", "task");
  assert.equal(pending("A"), false);
  assert.equal(state.current("A"), resumed);
  assert.equal(state.current("A")?.renderId, "task");
  notify(state, "A", "task", "error");
  assert.equal(state.current("A"), null);
});

test("disconnect: atomically retain all known task IDs and the first gap time", () => {
  const state = new TaskUiState();
  const running = state.begin("A", "first");
  state.acknowledge(running, "turn");
  const before = state.current("A")!;
  state.begin("B", "second");
  notify(state, "B", "second", "waiting_approval");
  const oldRead = state.beginApprovalRead("B");
  let changes = 0;
  state.subscribe(() => { changes++; });
  state.markDisconnected(100);
  state.markDisconnected(200);
  assert.equal(changes, 1);
  assert.equal(oldRead("B"), false);
  assert.equal(state.finish(before), false);
  state.acknowledge(before, "late");
  assert.deepEqual(state.current("A"), { conversationId: "A", taskId: "first", renderId: null, unresolvedSince: 100 });
  assert.deepEqual(state.current("B"), { conversationId: "B", taskId: "second", renderId: null, unresolvedSince: 100 });
  assert.equal(notify(state, "A", "turn", "completed"), null);
  assert.equal(notify(state, "B", "second", "waiting_approval")?.kind, "waiting_approval");
  assert.equal(state.current("B")?.unresolvedSince, undefined);
  assert.equal(state.current("A")?.unresolvedSince, 100);
  assert.equal(notify(state, "A", "first", "error")?.kind, "error");
  assert.equal(state.current("A"), null);
  assert.equal(state.current("B")?.taskId, "second");
});

test("disconnect: each later gap invalidates fresh session approval reads, even with no task", () => {
  const state = new TaskUiState();
  const idleRead = state.beginApprovalRead("A");
  state.markDisconnected(100);
  assert.equal(idleRead("A"), false);
  state.begin("A", "first");
  state.markDisconnected(200);
  const reconnectedRead = state.beginApprovalRead("A");
  state.markDisconnected(300);
  assert.equal(reconnectedRead("A"), false);
  assert.equal(state.current("A")?.unresolvedSince, 200);
});
