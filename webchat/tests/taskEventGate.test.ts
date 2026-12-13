import assert from "node:assert/strict";
import test from "node:test";
import {
  MAX_TASK_EVENT_BYTES,
  matchesCurrentTask,
  routeTaskEvent,
} from "../src/taskEventGate.ts";

const name = "chat_task_event";
const current = Object.freeze({ conversationId: "chat-A", taskId: "web-42" });
const completed = { ...current, kind: "completed" };
const waiting = { ...current, kind: "waiting_approval" };
const route = (payload: unknown) => routeTaskEvent(name, JSON.stringify(payload), current);

test("terminal wire kinds request reconciliation, not proof of success", () => {
  for (const kind of ["completed", "error"]) {
    assert.deepEqual(route({ taskId: current.taskId, kind, conversationId: current.conversationId }),
      { ...current, kind, action: "reconcile_run" });
  }
});

test("a waiting snapshot may omit approvals or carry a list; neither grants approval", () => {
  const expected = { ...waiting, action: "refresh_approvals" };
  assert.deepEqual(route(waiting), expected);
  assert.deepEqual(route({ ...waiting, approvals: [] }), expected);
  const record = {
    id: "req-1", toolName: "edit", argumentsJson: JSON.stringify({ title: '扫码, \\"{}[]' }),
    workspace: "/workspace/demo", riskLevel: "normal", reason: "请确认", summary: "编辑",
    createdAt: 1750000000000, expiresAt: 1750000090000,
  };
  assert.deepEqual(route({ ...waiting, approvals: [record] }), expected);
  assert.deepEqual(route({ ...waiting, approvals: [{ approved: true, token: "synthetic" }] }), expected);
});

test("another chat, another task and a missing active task cannot affect this run", () => {
  for (const kind of ["waiting_approval", "completed", "error"]) {
    assert.equal(route({ ...current, kind, conversationId: "chat-B" }), null);
    assert.equal(route({ ...current, kind, taskId: "web-41" }), null);
    assert.equal(routeTaskEvent(name, JSON.stringify({ ...current, kind }), null), null);
  }
});

test("a late refresh is stale after conversation or task changes", () => {
  const hint = route(waiting);
  assert.ok(hint);
  assert.equal(matchesCurrentTask(current, hint), true);
  assert.equal(matchesCurrentTask({ ...current, conversationId: "chat-B" }, hint), false);
  assert.equal(matchesCurrentTask({ ...current, taskId: "web-43" }, hint), false);
  assert.equal(matchesCurrentTask(null, hint), false);
});

test("reject missing, blank, non-string, oversized and control-bearing identities", () => {
  for (const field of ["taskId", "conversationId"] as const) {
    for (const bad of [undefined, null, 42, false, {}, [], "", " ", " chat-A", "bad\nID", "x".repeat(257)]) {
      const scope = { ...current, [field]: String(bad) };
      assert.equal(routeTaskEvent(name, JSON.stringify({ ...completed, [field]: bad }), scope), null);
    }
  }
});

test("reject malformed data, other event families and unknown routing fields", () => {
  for (const bad of [null, true, 42, {}, "", "not JSON", "null", "42", "[]", "{}", "{"]) {
    assert.equal(routeTaskEvent(name, bad, current), null);
  }
  for (const other of ["messages_replaced", "conversation_updated", "ping", ""]) {
    assert.equal(routeTaskEvent(other, JSON.stringify(completed), current), null);
  }
  for (const kind of ["cancelled", "success", "other", 0, null, undefined, ["error"]]) {
    assert.equal(route({ ...current, kind }), null);
  }
  assert.equal(route({ ...completed, approved: true }), null);
  assert.equal(route({ ...completed, approvals: [] }), null);
  assert.equal(route({ ...waiting, approvals: {} }), null);
  assert.equal(route({ ...waiting, approvals: null }), null);
});

test("reject duplicate routing fields, including escaped aliases", () => {
  const original = JSON.stringify(completed).slice(1);
  for (const prefix of ['"taskId":"web-41"', '"conversationId":"chat-B"', '"k\\u0069nd":"error"']) {
    assert.equal(routeTaskEvent(name, "{" + prefix + "," + original, current), null);
  }
});

test("honor the UTF-8 byte limit, including multibyte payloads", () => {
  const raw = JSON.stringify(completed);
  const exact = raw.padEnd(MAX_TASK_EVENT_BYTES);
  assert.equal(routeTaskEvent(name, exact, current)?.kind, "completed");
  assert.equal(routeTaskEvent(name, exact + " ", current), null);
  const large = JSON.stringify({ ...waiting, approvals: ["文".repeat(Math.ceil(MAX_TASK_EVENT_BYTES / 3))] });
  assert.ok(large.length < MAX_TASK_EVENT_BYTES);
  assert.equal(routeTaskEvent(name, large, current), null);
});
