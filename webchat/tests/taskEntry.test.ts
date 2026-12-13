import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { setImmediate as flush } from "node:timers/promises";
import { runInNewContext } from "node:vm";
import ts from "typescript";

// Boundary test: execute the actual App + useRealtime callbacks without a DOM,
// live EventSource, storage, or HTTP. Explicit render passes sample hook state;
// this is not a React renderer or a browser compatibility test.
function fixture() {
  const slots: any[] = [];
  let cursor = 0;
  let effects: Array<() => void> = [];
  const hooks = {
    useState(initial: any) {
      const i = cursor++;
      if (!(i in slots)) slots[i] = typeof initial === "function" ? initial() : initial;
      return [slots[i], (next: any) => {
        slots[i] = typeof next === "function" ? next(slots[i]) : next;
      }];
    },
    useRef(value: unknown) {
      const i = cursor++;
      return slots[i] ??= { current: value };
    },
    useEffect(run: () => void, deps: unknown[]) {
      const i = cursor++;
      if (!slots[i] || deps.some((x, j) => slots[i][j] !== x)) effects.push(run);
      slots[i] = deps;
    },
    useSyncExternalStore(_subscribe: unknown, get: () => unknown) { return get(); },
  };
  const views = new Map<string, any>();
  function jsx(name: string, props: any) { views.set(name, props); return null; }
  let events: { onopen: () => void; onerror: () => void };
  const listeners = new Map<string, (e: { data: string }) => void>();
  const runs: Array<ReturnType<typeof Promise.withResolvers<any>>> = [];
  const conversations = [{ id: "A" }, { id: "B" }];
  const calls: string[] = [];
  const methods: string[] = [];
  const cacheModes: Array<string | undefined> = [];
  let messages = Promise.resolve<unknown[]>([]);
  let approvals = Promise.resolve<unknown[]>([]);
  let cancellation = Promise.resolve<unknown>({ cancelled: true });
  let creating = Promise.resolve<unknown>({ id: "new" });
  let decisions = Promise.resolve<unknown>({ accepted: true });
  const api = {
    setAuthToken() {},
    eventsUrl: () => "synthetic",
    async request(path: string, options: { method?: string; cache?: string } = {}) {
      calls.push(path);
      methods.push(options.method ?? "GET");
      cacheModes.push(options.cache);
      if (path === "/session/bootstrap" || path === "/bootstrap") return {};
      if (path === "/conversations") return options.method === "POST" ? creating : conversations;
      if (path.endsWith("/messages")) return messages;
      if (path.endsWith("/cancel")) return cancellation;
      if (path.endsWith("/approvals")) return approvals;
      if (path.includes("/approvals/")) return decisions;
      if (path.endsWith("/runs")) {
        const run = Promise.withResolvers<any>();
        runs.push(run);
        return run.promise;
      }
      throw new Error("Unexpected fixture path: " + path);
    },
  };
  const cache = new Map<string, any>();
  function load(name: string): any {
    if (name === "react") return hooks;
    if (name === "react/jsx-runtime") return { jsx, jsxs: jsx };
    if (name.includes("/components/")) {
      const component = name.split("/").at(-1)!;
      return { [component]: component };
    }
    if (name === "./api" || name === "../api") return api;
    if (cache.has(name)) return cache.get(name);
    const fileName = name === "./App" ? "App.tsx" : name.slice(2) + ".ts";
    const source = readFileSync(new URL("../src/" + fileName, import.meta.url), "utf8");
    const js = ts.transpileModule(source, { fileName, compilerOptions: {
      target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX,
    } }).outputText;
    const exports = {};
    runInNewContext(js, {
      exports, require: load, URL, URLSearchParams, TextEncoder,
      window: { location: { href: "https://fixture.invalid/", search: "" }, addEventListener() {}, setTimeout() {} },
      localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
      crypto: { randomUUID: () => "task-" + (runs.length + 1) },
      EventSource: class {
        onerror!: () => void;
        onopen!: () => void;
        constructor() { events = this; }
        addEventListener(name: string, fn: (e: { data: string }) => void) { listeners.set(name, fn); }
      },
    });
    cache.set(name, exports);
    return exports;
  }
  const App = load("./App").default;
  function render(component = "ChatPanel") {
    cursor = 0;
    effects = [];
    views.clear();
    App();
    effects.forEach(fn => fn());
    return views.get(component);
  }
  return {
    render, runs, calls, methods, cacheModes,
    disconnect() { events.onerror(); render(); },
    reconnect() { events.onopen(); render(); },
    draft() { render("ConversationSidebar").onCreate({ mode: "normal" }); render(); },
    setCreation(value: Promise<unknown>) { creating = value; },
    setCancellation(value: Promise<unknown>) { cancellation = value; },
    setMessages(value: Promise<unknown[]>) { messages = value; },
    async login() { await render("LoginView").onLogin("synthetic"); render(); },
    async select(id: string) { render("ConversationSidebar").onSelect({ id }); await flush(); },
    setApprovals(value: Promise<unknown[]>) { approvals = value; },
    setDecision(value: Promise<unknown>) { decisions = value; },
    emit(data: unknown, name = "chat_task_event") {
      const send = listeners.get(name);
      assert.ok(send);
      send({ data: typeof data === "string" ? data : JSON.stringify(data) });
    },
  };
}

test("entry: SSE stays raw through the hook and cannot clear another task", async () => {
  const ui = fixture();
  await ui.login();
  const sending = ui.render().onSend("first", []);
  ui.emit('{"conversationId":"B","conversationId":"A","taskId":"task-1","kind":"completed"}');
  ui.emit({ conversationId: "A", taskId: "old", kind: "completed" });
  ui.emit({ conversationId: "B", taskId: "task-1", kind: "error" });
  assert.equal(ui.render().activeTaskId, "task-1");
  ui.emit({ conversationId: "A", messages: [{ id: "message" }] }, "messages_replaced");
  assert.equal(ui.render().messages[0].id, "message");
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "error" });
  ui.runs[0].resolve({ taskId: "task-1", turnId: "late" });
  await sending;
  assert.equal(ui.render().activeTaskId, null);
  assert.equal(ui.render().messages[0].id, "message");
});

test("entry: never render wire approval cards; discard late list after completion", async () => {
  const ui = fixture();
  await ui.login();
  const sending = ui.render().onSend("first", []);
  const slow = Promise.withResolvers<unknown[]>();
  ui.setApprovals(slow.promise);
  const scope = { conversationId: "A", taskId: "task-1" };
  ui.emit({ ...scope, kind: "waiting_approval", approvals: [{ id: "untrusted" }] });
  assert.equal(ui.calls.at(-1), "/conversations/A/approvals");
  assert.equal(ui.render().approvals.length, 0);
  ui.runs[0].resolve({ taskId: "task-1" });
  await sending;
  assert.equal(ui.render().activeTaskId, null);
  ui.emit({ ...scope, kind: "completed" });
  slow.resolve([{ id: "stale" }]);
  await flush();
  assert.equal(ui.render().approvals.length, 0);
});

test("entry: navigation during a POST preserves the new selection and task", async () => {
  const ui = fixture();
  await ui.login();
  const first = ui.render().onSend("first", []);
  await ui.select("B");
  assert.equal(ui.render().activeTaskId, null);
  assert.equal(ui.render().sending, false);
  const second = ui.render().onSend("second", []);
  ui.runs[0].resolve({ conversation: { id: "A" }, taskId: "task-1" });
  assert.equal(await first, false);
  assert.equal(ui.render().sending, true);
  assert.equal(ui.render().conversation.id, "B");
  assert.equal(ui.render().activeTaskId, "task-2");
  const before = ui.calls.length;
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "waiting_approval" });
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "completed" });
  assert.equal(ui.calls.length, before);
  assert.equal(ui.render().activeTaskId, "task-2");
  ui.runs[1].resolve({ taskId: "task-2" });
  await second;
  await flush();
  await ui.select("A");
  assert.equal(ui.render().activeTaskId, null);
  await ui.select("B");
  assert.equal(ui.render().activeTaskId, "task-2");
});

test("entry: matched terminal wins over a delayed approval response", async () => {
  const ui = fixture();
  await ui.login();
  const sending = ui.render().onSend("first", []);
  const scope = { conversationId: "A", taskId: "task-1" };
  ui.setApprovals(Promise.resolve([{ id: "from-host" }]));
  ui.emit({ ...scope, kind: "waiting_approval" });
  ui.runs[0].resolve({ taskId: "task-1" });
  await sending;
  await flush();
  assert.equal(ui.render().approvals[0].id, "from-host");
  const answer = Promise.withResolvers<unknown>();
  ui.setDecision(answer.promise);
  const deciding = ui.render().onResolveApproval("from-host", true);
  ui.emit({ ...scope, kind: "completed" });
  answer.resolve({ accepted: true, taskId: "task-1" });
  await deciding;
  assert.equal(ui.render().activeTaskId, null);
  assert.equal(ui.render().approvals.length, 0);
});

async function started() {
  const ui = fixture();
  await ui.login();
  const pending = ui.render().onSend("first", []);
  ui.runs[0].resolve({ taskId: "task-1", turnId: "turn-1" });
  await pending;
  await flush();
  assert.equal(ui.render().activeTaskId, "turn-1");
  return ui;
}

test("reconnect: missing terminal stays unresolved; only two session GETs, never probing via cancel", async () => {
  const ui = await started();
  const oldPanel = ui.render();
  ui.disconnect();
  const gap = ui.render().unresolvedSince;
  assert.ok(Number.isFinite(gap));
  assert.equal(ui.render().activeTaskId, null);
  assert.equal(ui.render().offline, true);
  assert.equal(await oldPanel.onSend("duplicate", []), false);
  oldPanel.onCancel();
  ui.disconnect();
  ui.setMessages(Promise.resolve([{ id: "history", isError: true, content: { status: "completed" } }]));
  const before = ui.calls.length;
  ui.reconnect();
  ui.reconnect();
  await flush();
  assert.deepEqual(ui.calls.slice(before), ["/conversations/A/messages", "/conversations/A/approvals"]);
  assert.deepEqual(ui.methods.slice(before), ["GET", "GET"]);
  assert.deepEqual(ui.cacheModes.slice(before), ["no-store", "no-store"]);
  assert.equal(ui.render().messages[0].id, "history");
  assert.equal(ui.render().offline, false);
  assert.equal(ui.render().activeTaskId, null);
  assert.equal(ui.render().unresolvedSince, gap);
  assert.equal(ui.render().awaitingApproval, false);
  assert.equal(await ui.render().onSend("duplicate", []), false);
  ui.render().onCancel();
  oldPanel.onCancel();
  assert.equal(ui.runs.length, 1);
  assert.equal(ui.calls.some(path => path.endsWith("/cancel")), false);
  for (const event of [
    { conversationId: "B", taskId: "task-1", kind: "completed" },
    { conversationId: "A", taskId: "turn-1", kind: "completed" },
    { conversationId: "A", taskId: "task-1", kind: "unknown" },
  ]) ui.emit(event);
  assert.equal(ui.render().unresolvedSince, gap);
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "completed" });
  assert.equal(ui.render().unresolvedSince, null);
  assert.equal(ui.render().activeTaskId, null);
  const next = ui.render().onSend("next", []);
  assert.equal(ui.runs.length, 2);
  ui.runs[1].resolve({ taskId: "task-2" });
  await next;
});

test("reconnect: a host approval list alone cannot resume or authorize the unknown run", async () => {
  const ui = await started();
  const scope = { conversationId: "A", taskId: "task-1" };
  ui.setApprovals(Promise.resolve([{ id: "card" }]));
  ui.emit({ ...scope, kind: "waiting_approval" });
  await flush();
  const waiting = ui.render();
  assert.equal(waiting.awaitingApproval, true);
  ui.disconnect();
  assert.equal(ui.render().approvals.length, 0);
  ui.reconnect();
  await flush();
  assert.equal(ui.render().approvals[0].id, "card");
  assert.ok(ui.render().unresolvedSince);
  await waiting.onResolveApproval("card", false);
  await ui.render().onResolveApproval("card", true);
  assert.ok(!ui.calls.some(path => path.endsWith("/approvals/card")));
  ui.emit({ ...scope, kind: "waiting_approval" });
  await flush();
  assert.equal(ui.render().unresolvedSince, null);
  assert.equal(ui.render().awaitingApproval, true);
  assert.equal(await ui.render().onSend("overlap", []), false);
  ui.setDecision(Promise.resolve({ accepted: true, taskId: "task-1" }));
  await ui.render().onResolveApproval("card", true);
  assert.equal(ui.calls.filter(path => path.endsWith("/approvals/card")).length, 1);
  assert.equal(ui.render().activeTaskId, "task-1");
});

test("reconnect: terminal and newer SSE snapshots win over late GET results", async () => {
  const ui = await started();
  ui.disconnect();
  const staleMessages = Promise.withResolvers<unknown[]>();
  const staleApprovals = Promise.withResolvers<unknown[]>();
  ui.setMessages(staleMessages.promise);
  ui.setApprovals(staleApprovals.promise);
  ui.reconnect();
  ui.emit({ conversationId: "A", messages: [{ id: "new" }] }, "messages_replaced");
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "error" });
  staleMessages.resolve([{ id: "stale" }]);
  staleApprovals.resolve([{ id: "stale" }]);
  await flush();
  assert.equal(ui.render().messages[0].id, "new");
  assert.equal(ui.render().approvals.length, 0);
  assert.equal(ui.render().unresolvedSince, null);
  assert.equal(ui.render().activeTaskId, null);
});

test("reconnect: new session remains usable while old run stays scoped across navigation", async () => {
  const ui = await started();
  ui.disconnect();
  const gap = ui.render().unresolvedSince;
  const late = Promise.withResolvers<unknown[]>();
  ui.setMessages(late.promise);
  ui.setApprovals(late.promise);
  ui.reconnect();
  ui.setMessages(Promise.resolve([{ id: "B-message" }]));
  ui.setApprovals(Promise.resolve([]));
  await ui.select("B");
  late.reject(new Error("obsolete A read"));
  await flush();
  assert.equal(ui.render().globalError, "");
  assert.equal(ui.render().messages[0].id, "B-message");
  assert.equal(ui.render().unresolvedSince, null);
  const second = ui.render().onSend("B", []);
  ui.runs[1].resolve({ taskId: "task-2" });
  await second;
  await flush();
  assert.equal(ui.render().activeTaskId, "task-2");
  await ui.select("A");
  assert.equal(ui.render().unresolvedSince, gap);
  ui.emit({ conversationId: "B", taskId: "task-2", kind: "completed" });
  assert.equal(ui.render().unresolvedSince, gap);
  await ui.select("B");
  assert.equal(ui.render().activeTaskId, null);
});

test("reconnect: retries cannot resurrect or finish a run through pre-gap POST responses", async () => {
  for (const lost of ["send", "cancel", "approval"]) {
    const ui = fixture();
    await ui.login();
    const first = ui.render().onSend("first", []);
    const late = Promise.withResolvers<unknown>();
    let action: Promise<unknown> | undefined;
    if (lost !== "send") {
      ui.runs[0].resolve({ taskId: "task-1" });
      await first;
      await flush();
      if (lost === "cancel") {
        ui.setCancellation(late.promise);
        ui.render().onCancel();
        assert.equal(ui.calls.at(-1), "/tasks/task-1/cancel");
      } else {
        ui.setApprovals(Promise.resolve([{ id: "card" }]));
        ui.emit({ conversationId: "A", taskId: "task-1", kind: "waiting_approval" });
        await flush();
        ui.setDecision(late.promise);
        action = ui.render().onResolveApproval("card", true);
        assert.equal(ui.calls.at(-1), "/conversations/A/approvals/card");
      }
    }
    ui.disconnect();
    const gap = ui.render().unresolvedSince;
    ui.reconnect();
    if (lost === "send") ui.runs[0].resolve({ taskId: "task-1", turnId: "late" });
    else late.resolve({ cancelled: true, accepted: true, taskId: "task-1" });
    await first;
    await action;
    await flush();
    assert.ok(gap);
    assert.equal(ui.render().unresolvedSince, gap);
    assert.equal(ui.render().activeTaskId, null);
  }
});

test("reconnect: fresh open is not a reconnect, errors do not infer completion", async () => {
  const ui = await started();
  const before = ui.calls.length;
  ui.reconnect();
  assert.equal(ui.calls.length, before);
  ui.disconnect();
  const gap = ui.render().unresolvedSince;
  const failure = Promise.withResolvers<unknown[]>();
  ui.setMessages(failure.promise);
  ui.setApprovals(failure.promise);
  ui.reconnect();
  failure.reject(new Error("read unavailable"));
  await flush();
  assert.equal(ui.render().unresolvedSince, gap);
  assert.ok(ui.render().globalError.includes("read unavailable"));
  assert.equal(ui.render().approvals.length, 0);
  assert.equal(await ui.render().onSend("duplicate", []), false);
});

test("reconnect: no implicit POST when draft creation straddles a gap", async () => {
  const ui = fixture();
  await ui.login();
  ui.draft();
  const created = Promise.withResolvers<unknown>();
  ui.setCreation(created.promise);
  const sending = ui.render().onSend("draft", []);
  ui.disconnect();
  ui.reconnect();
  created.resolve({ id: "new" });
  await flush();
  assert.equal(ui.runs.length, 0);
  assert.equal(await sending, false);
  assert.equal(ui.calls.filter(path => path.endsWith("/runs")).length, 0);
});

test("reconnect: a second gap invalidates unresolved reads and events in the gap are ignored", async () => {
  const ui = await started();
  ui.disconnect();
  const gap = ui.render().unresolvedSince;
  const old = Promise.withResolvers<unknown[]>();
  ui.setMessages(old.promise);
  ui.setApprovals(old.promise);
  ui.reconnect();
  ui.disconnect();
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "completed" });
  old.resolve([{ id: "old" }]);
  await flush();
  assert.equal(ui.render().approvals.length, 0);
  assert.notEqual(ui.render().messages[0]?.id, "old");
  ui.setMessages(Promise.resolve([{ id: "new" }]));
  ui.setApprovals(Promise.resolve([]));
  ui.reconnect();
  await flush();
  assert.equal(ui.render().messages[0].id, "new");
  assert.ok(gap);
  assert.equal(ui.render().unresolvedSince, gap);
});

test("reconnect: request forwards the no-store read policy without changing the method", async () => {
  const file = readFileSync(new URL("../src/api.ts", import.meta.url), "utf8");
  const js = ts.transpileModule(file, { compilerOptions: {
    target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS,
  } }).outputText;
  const sent: Array<{ method: string; cache: string }> = [];
  const api: any = {};
  runInNewContext(js, {
    exports: api, URL, window: { location: { origin: "https://fixture.invalid" } },
    fetch: async (_url: URL, init: { method: string; cache: string }) => {
      sent.push(init);
      return { ok: true, text: async () => "[]" };
    },
  });
  await api.request("/conversations/A/messages", { cache: "no-store" });
  assert.equal(sent.length, 1);
  assert.equal(sent[0].method, "GET");
  assert.equal(sent[0].cache, "no-store");
});

for (const [cancelled, expected] of [[true, "cancel_requested"], [false, "cancel_missing"]] as const) {
  test("stop receipt: cancelled=" + cancelled + " never settles a task", async () => {
    const ui = await started();
    ui.emit({ conversationId: "A", messages: [{ id: "keep" }] }, "messages_replaced");
    const before = ui.calls.length;
    ui.setCancellation(Promise.resolve({ cancelled }));
    ui.render().onCancel();
    await flush();
    const panel = ui.render();
    assert.equal(panel.unresolvedReason, expected);
    assert.ok(Number.isFinite(panel.unresolvedSince));
    assert.equal(panel.activeTaskId, null);
    assert.equal(panel.awaitingApproval, false);
    assert.equal(panel.messages[0].id, "keep");
    assert.equal(await panel.onSend("not a retry", []), false);
    panel.onCancel();
    ui.emit({ conversationId: "A", taskId: "task-1", kind: "waiting_approval" });
    ui.emit({ conversationId: "B", taskId: "task-1", kind: "completed" });
    assert.equal(ui.render().unresolvedSince, panel.unresolvedSince);
    assert.deepEqual(ui.calls.slice(before), ["/tasks/task-1/cancel"]);
    assert.deepEqual(ui.methods.slice(before), ["POST"]);
    ui.emit({ conversationId: "A", taskId: "task-1", kind: "completed" });
    assert.equal(ui.render().unresolvedSince, null);
    assert.equal(ui.render().unresolvedReason, undefined);
  });
}

test("stop receipt: lock immediately, including callbacks captured before the first click", async () => {
  const ui = await started();
  const slow = Promise.withResolvers<unknown>();
  ui.setCancellation(slow.promise);
  const old = ui.render();
  const before = ui.calls.length;
  old.onCancel();
  old.onCancel();
  assert.deepEqual(ui.calls.slice(before), ["/tasks/task-1/cancel"]);
  const since = ui.render().unresolvedSince;
  assert.ok(Number.isFinite(since));
  assert.equal(ui.render().unresolvedReason, "cancel_uncertain");
  assert.equal(ui.render().activeTaskId, null);
  assert.equal(await old.onSend("second", []), false);
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "waiting_approval" });
  assert.equal(ui.render().awaitingApproval, false);
  slow.resolve({ cancelled: true });
  await flush();
  assert.equal(ui.render().unresolvedSince, since);
  assert.equal(ui.render().unresolvedReason, "cancel_requested");
  assert.deepEqual(ui.calls.slice(before), ["/tasks/task-1/cancel"]);
});

test("stop receipt: a broken response, nonboolean field or rejected transport stays unconfirmed", async () => {
  for (const body of [null, {}, "ok", { cancelled: "false" }, { cancelled: 1 }, new Error("lost")]) {
    const ui = await started();
    const slow = Promise.withResolvers<unknown>();
    ui.setCancellation(slow.promise);
    const before = ui.calls.length;
    ui.render().onCancel();
    if (body instanceof Error) slow.reject(body);
    else slow.resolve(body);
    await flush();
    const panel = ui.render();
    assert.equal(panel.unresolvedReason, "cancel_uncertain");
    assert.equal(panel.activeTaskId, null);
    assert.equal(await panel.onSend("repeat", []), false);
    panel.onCancel();
    assert.deepEqual(ui.calls.slice(before), ["/tasks/task-1/cancel"]);
  }
});

test("stop receipt: an exact terminal and subsequent run win over a late stop response", async () => {
  for (const kind of ["completed", "error"]) {
    const ui = await started();
    const late = Promise.withResolvers<unknown>();
    ui.setCancellation(late.promise);
    ui.render().onCancel();
    assert.equal(ui.render().unresolvedReason, "cancel_uncertain");
    ui.emit({ conversationId: "A", taskId: "task-1", kind });
    assert.equal(ui.render().unresolvedSince, null);
    const next = ui.render().onSend("another", []);
    assert.equal(ui.runs.length, 2);
    late.resolve({ cancelled: false });
    await flush();
    assert.equal(ui.render().activeTaskId, "task-2");
    assert.equal(ui.render().unresolvedSince, null);
    ui.runs[1].resolve({ taskId: "task-2" });
    await next;
  }
});

test("stop receipt: a stream gap invalidates the pending classification and keeps controls locked", async () => {
  const ui = await started();
  const slow = Promise.withResolvers<unknown>();
  ui.setCancellation(slow.promise);
  ui.render().onCancel();
  const since = ui.render().unresolvedSince;
  ui.disconnect();
  ui.setApprovals(Promise.resolve([{ id: "card" }]));
  ui.reconnect();
  slow.resolve({ cancelled: true });
  await flush();
  const panel = ui.render();
  assert.equal(panel.unresolvedReason, "cancel_uncertain");
  assert.equal(panel.unresolvedSince, since);
  assert.equal(panel.approvals[0].id, "card");
  await panel.onResolveApproval("card", true);
  assert.ok(!ui.calls.some(path => path.endsWith("/approvals/card")));
});

test("stop receipt: changing chats does not move or drop unresolved stop state", async () => {
  const ui = await started();
  const slow = Promise.withResolvers<unknown>();
  ui.setCancellation(slow.promise);
  ui.render().onCancel();
  await ui.select("B");
  const next = ui.render().onSend("B", []);
  slow.resolve({ cancelled: false });
  await flush();
  assert.equal(ui.render().activeTaskId, "task-2");
  assert.equal(ui.render().unresolvedSince, null);
  ui.runs[1].resolve({ taskId: "task-2" });
  await next;
  await flush();
  await ui.select("A");
  assert.equal(ui.render().unresolvedReason, "cancel_missing");
  assert.equal(ui.render().activeTaskId, null);
});
