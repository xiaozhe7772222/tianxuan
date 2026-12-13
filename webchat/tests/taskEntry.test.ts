import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { setImmediate as flush } from "node:timers/promises";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import { inspectWrite, limits } from "./contracts/workspaceBoundary.ts";

// Boundary test: execute the actual App + useRealtime callbacks without a DOM,
// live EventSource, storage, or HTTP. Explicit render passes sample hook state;
// this is not a React renderer or a browser compatibility test.
function fixture(omitEncoder = false) {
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
    useMemo<T>(factory: () => T, deps: unknown[]) {
      const i = cursor++;
      if (!slots[i] || deps.some((x, j) => slots[i].deps[j] !== x)) slots[i] = { value: factory(), deps };
      return slots[i].value;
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
  const files: Array<{
    method: string;
    body?: unknown;
    query?: unknown;
    reply: ReturnType<typeof Promise.withResolvers<unknown>>;
  }> = [];
  const listings: Array<ReturnType<typeof Promise.withResolvers<unknown>>> = [];
  const confirmations: string[] = [];
  const listedPaths: unknown[] = [];
  const createdWorkspaces: unknown[] = [];
  let bootstrapRoot: { path: string; payload: unknown } | null = null;
  let discard = false;
  let beforeConfirmReturns: (() => void) | undefined;
  const conversations = [{ id: "A" }, { id: "B" }];
  const calls: string[] = [];
  const methods: string[] = [];
  const cacheModes: Array<string | undefined> = [];
  let messages = Promise.resolve<unknown[]>([]);
  let approvals = Promise.resolve<unknown[]>([]);
  let cancellation = Promise.resolve<unknown>({ cancelled: true });
  let creating = Promise.resolve<unknown>({ id: "new" });
  let decisions = Promise.resolve<unknown>({ accepted: true });
  let runHttpStatus: number | undefined;
  // Exercise api.ts's real non-2xx path against an isolated response, never a socket.
  const transport: any = {};
  const source = readFileSync(new URL("../src/api.ts", import.meta.url), "utf8");
  const compiled = ts.transpileModule(source, { compilerOptions: {
    target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS,
  } }).outputText;
  runInNewContext(compiled, {
    exports: transport, URL, window: { location: { origin: "https://fixture.invalid" } },
    fetch: async () => ({
      ok: false, status: runHttpStatus, text: async () => JSON.stringify({ error: "refused-" + runHttpStatus }),
    }),
  });
  const api = {
    ...transport,
    setAuthToken() {},
    eventsUrl: () => "synthetic",
    async request(path: string, options: {
      method?: string; cache?: string; body?: unknown; query?: unknown;
    } = {}) {
      calls.push(path);
      methods.push(options.method ?? "GET");
      cacheModes.push(options.cache);
      if (path === "/bootstrap" && bootstrapRoot) {
        return { workspace: { workspace: { rootPath: bootstrapRoot.path }, root: { path: bootstrapRoot.path } } };
      }
      if (path === "/conversations" && options.method === "POST") {
        createdWorkspaces.push((options.body as { workspace?: unknown }).workspace);
      }
      if (path === "/workspaces") {
        listedPaths.push((options.query as { path: unknown }).path);
        if (bootstrapRoot) {
          const { payload } = bootstrapRoot;
          bootstrapRoot = null;
          return payload;
        }
        const pending = Promise.withResolvers<unknown>();
        listings.push(pending);
        return pending.promise;
      }
      if (path === "/workspaces/file") {
        const reply = Promise.withResolvers<unknown>();
        files.push({ method: options.method ?? "GET", body: options.body, query: options.query, reply });
        return reply.promise;
      }
      if (path === "/session/bootstrap" || path === "/bootstrap") return {};
      if (path === "/conversations") return options.method === "POST" ? creating : conversations;
      if (path.endsWith("/messages")) return messages;
      if (path.endsWith("/cancel")) return cancellation;
      if (path.endsWith("/approvals")) return approvals;
      if (path.includes("/approvals/")) return decisions;
      if (path.endsWith("/runs")) {
        if (runHttpStatus !== undefined) return transport.request(path, options);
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
      exports, require: load, URL, URLSearchParams, TextEncoder: omitEncoder ? undefined : TextEncoder,
      window: {
        location: { href: "https://fixture.invalid/", search: "" }, addEventListener() {}, setTimeout() {},
        confirm(message: string) {
          confirmations.push(message);
          const answer = discard;
          // Simulate a state change after the answer but before control returns to Save.
          const intervene = beforeConfirmReturns;
          beforeConfirmReturns = undefined;
          intervene?.();
          return answer;
        },
      },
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
    render, runs, calls, methods, cacheModes, files, listings, confirmations, listedPaths, createdWorkspaces,
    setRoot(payload: unknown, path = "/workspace") { bootstrapRoot = { path, payload }; },
    allowDiscard(answer: boolean) { discard = answer; },
    afterNextAnswer(intervene: () => void) { beforeConfirmReturns = intervene; },
    setRunHttpStatus(status: number) { runHttpStatus = status; },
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

test("run receipt: lost response without SSE error keeps the transcript, draft and task lock", async () => {
  const ui = fixture();
  await ui.login();
  ui.emit({ conversationId: "A", messages: [{ id: "history" }] }, "messages_replaced");
  const before = ui.calls.length;
  const old = ui.render();
  const sending = old.onSend("retained", []);
  ui.runs[0].reject(new Error("connection reset"));
  assert.equal(await sending, false);
  await flush();
  const panel = ui.render();
  assert.deepEqual(ui.calls.slice(before), ["/conversations/A/runs"]);
  assert.equal(panel.messages[0].id, "history");
  assert.equal(panel.messages[1].content.text, "retained");
  assert.equal(panel.unresolvedReason, "send_uncertain");
  assert.ok(Number.isFinite(panel.unresolvedSince));
  assert.equal(panel.activeTaskId, null);
  assert.equal(panel.sending, false);
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "waiting_approval" });
  ui.emit({ conversationId: "B", taskId: "task-1", kind: "completed" });
  assert.equal(ui.render().unresolvedSince, panel.unresolvedSince);
  assert.equal(await old.onSend("duplicate", []), false);
  panel.onCancel();
  assert.deepEqual(ui.methods.slice(before), ["POST"]);
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "error" });
  assert.equal(ui.render().unresolvedSince, null);
  assert.equal(ui.render().messages[0].id, "history");
});

test("run receipt: never probe or delete a newly created chat after an uncertain POST", async () => {
  const ui = fixture();
  await ui.login();
  ui.draft();
  const before = ui.calls.length;
  const send = ui.render().onSend("draft", []);
  await flush();
  ui.runs[0].reject(new Error("lost response"));
  assert.equal(await send, false);
  await flush();
  assert.deepEqual(ui.calls.slice(before), ["/conversations", "/conversations/new/runs"]);
  assert.deepEqual(ui.methods.slice(before), ["POST", "POST"]);
  const panel = ui.render();
  assert.equal(panel.conversation.id, "new");
  assert.equal(panel.messages[0].content.text, "draft");
  assert.equal(panel.unresolvedReason, "send_uncertain");
  assert.equal(await panel.onSend("draft", []), false);
  assert.equal(ui.runs.length, 1);
});

test("run receipt: missing or inconsistent 2xx identity does not acknowledge the draft", async () => {
  for (const value of [null, "OK", {}, { taskId: "other" }, { taskId: 1 },
    { taskId: "task-1", conversation: { id: "B" } },
    { taskId: "task-1", conversation: null },
    { taskId: "task-1", conversation: { id: "A", mode: "unexpected" } },
    { taskId: "task-1", turnId: "" }, { taskId: "task-1", turnId: " leading" },
    { taskId: "task-1", turnId: "line\nbreak" }, { taskId: "task-1", turnId: "x".repeat(257) },
    { taskId: "task-1", conversationMode: "unknown" },
    { taskId: "task-1", turnId: false }]) {
    const ui = fixture();
    await ui.login();
    const before = ui.calls.length;
    const send = ui.render().onSend("first", []);
    ui.runs[0].resolve(value);
    assert.equal(await send, false);
    assert.equal(ui.render().unresolvedReason, "send_uncertain");
    assert.equal(ui.render().conversation.id, "A");
    assert.deepEqual(ui.calls.slice(before), ["/conversations/A/runs"]);
  }
});

test("run receipt: a matching acknowledgement retains running state until an exact terminal", async () => {
  const ui = fixture();
  await ui.login();
  const send = ui.render().onSend("first", []);
  ui.runs[0].resolve({ taskId: "task-1", conversationMode: "normal", conversation: { id: "A" } });
  assert.equal(await send, true);
  await flush();
  assert.equal(ui.render().activeTaskId, "task-1");
  assert.equal(ui.render().unresolvedSince, null);
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "completed" });
  assert.equal(ui.render().activeTaskId, null);
});

test("run receipt: an explicit transport refusal preserves history without a retry or status probe", async () => {
  for (const status of [401, 413, 431]) {
    const ui = fixture();
    await ui.login();
    ui.emit({ conversationId: "A", messages: [{ id: "history" }] }, "messages_replaced");
    ui.setRunHttpStatus(status);
    const before = ui.calls.length;
    assert.equal(await ui.render().onSend("draft", []), false);
    await flush();
    assert.deepEqual(ui.calls.slice(before), ["/conversations/A/runs"]);
    const panel = ui.render();
    assert.equal(panel.messages.length, 1);
    assert.equal(panel.messages[0].id, "history");
    assert.equal(panel.activeTaskId, null);
    assert.equal(panel.unresolvedSince, null);
    assert.ok(panel.globalError.includes("refused-" + status));
  }
});

test("run receipt: 400, other ambiguous HTTP failures and status-shaped exceptions are not proof of refusal", async () => {
  for (const status of [400, 404, 500, 503, null]) {
    const ui = fixture();
    await ui.login();
    if (status !== null) ui.setRunHttpStatus(status);
    const before = ui.calls.length;
    const send = ui.render().onSend("first", []);
    if (status === null) ui.runs[0].reject({ status: 413, message: "not a response" });
    assert.equal(await send, false);
    assert.equal(ui.render().unresolvedReason, "send_uncertain");
    assert.deepEqual(ui.calls.slice(before), ["/conversations/A/runs"]);
  }
});

test("run receipt: an ambiguous response for A stays scoped while B has a different active task", async () => {
  const ui = fixture();
  await ui.login();
  const send = ui.render().onSend("A", []);
  await ui.select("B");
  const newer = ui.render().onSend("B", []);
  ui.runs[0].reject(new Error("old failure"));
  assert.equal(await send, false);
  assert.equal(ui.render().conversation.id, "B");
  assert.equal(ui.render().globalError, "");
  assert.equal(ui.render().activeTaskId, "task-2");
  ui.runs[1].resolve({ taskId: "task-2" });
  await newer;
  await flush();
  await ui.select("A");
  assert.equal(ui.render().unresolvedReason, "send_uncertain");
  assert.equal(await ui.render().onSend("duplicate", []), false);
});

test("run receipt: a late failure cannot replace a terminal or a subsequent run", async () => {
  for (const kind of ["completed", "error"]) {
    const ui = fixture();
    await ui.login();
    const send = ui.render().onSend("first", []);
    ui.emit({ conversationId: "A", taskId: "task-1", kind });
    const next = ui.render().onSend("second", []);
    ui.runs[0].reject(new Error("late"));
    assert.equal(await send, false);
    assert.equal(ui.render().activeTaskId, "task-2");
    assert.equal(ui.render().unresolvedSince, null);
    ui.runs[1].resolve({ taskId: "task-2" });
    await next;
  }
});

test("run receipt: a double submit while a draft acquires its ID creates one chat and one run", async () => {
  const ui = fixture();
  await ui.login();
  ui.draft();
  const pending = Promise.withResolvers<unknown>();
  ui.setCreation(pending.promise);
  const before = ui.calls.length;
  const draft = ui.render();
  const first = draft.onSend("first", []);
  const duplicate = draft.onSend("duplicate", []);
  assert.deepEqual(ui.calls.slice(before), ["/conversations"]);
  assert.equal(await duplicate, false);
  pending.resolve({ id: "new" });
  await flush();
  assert.equal(ui.runs.length, 1);
  ui.runs[0].resolve({ taskId: "task-1" });
  assert.equal(await first, true);
});

test("run receipt: an invalid new-conversation identity never becomes a run URL", async () => {
  for (const value of [null, {}, { id: 3 }, { id: "" }, { id: " " }, { id: "a/b" },
    { id: "new", mode: "other" }, { id: ".." }, { id: "a?b" }, { id: "a".repeat(257) }]) {
    const ui = fixture();
    await ui.login();
    ui.draft();
    ui.setCreation(Promise.resolve(value));
    const before = ui.calls.length;
    const sending = ui.render().onSend("draft", []);
    await flush();
    assert.deepEqual(ui.calls.slice(before), ["/conversations"]);
    assert.equal(await sending, false);
    assert.equal(ui.render().conversation.id, "");
    assert.equal(ui.runs.length, 0);
    assert.ok(ui.render().globalError.length > 0);
  }
});

test("run receipt: a delayed acknowledgement across a stream gap does not clear the draft", async () => {
  const ui = fixture();
  await ui.login();
  const send = ui.render().onSend("first", []);
  ui.disconnect();
  const since = ui.render().unresolvedSince;
  ui.reconnect();
  const before = ui.calls.length;
  ui.runs[0].resolve({ taskId: "task-1", conversation: { id: "A", title: "late" } });
  assert.equal(await send, false);
  assert.equal(ui.render().unresolvedSince, since);
  assert.notEqual(ui.render().conversation.title, "late");
  assert.equal(ui.calls.length, before);
});

test("run receipt: waiting before a lost reply cannot authorize approval after the loss", async () => {
  const ui = fixture();
  await ui.login();
  const send = ui.render().onSend("first", []);
  ui.setApprovals(Promise.resolve([{ id: "card" }]));
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "waiting_approval" });
  await flush();
  const waiting = ui.render();
  assert.equal(waiting.awaitingApproval, true);
  const before = ui.calls.length;
  ui.runs[0].reject(new Error("lost"));
  assert.equal(await send, false);
  assert.equal(ui.render().unresolvedReason, "send_uncertain");
  await waiting.onResolveApproval("card", true);
  assert.equal(ui.calls.length, before);
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "completed" });
  assert.equal(ui.render().unresolvedSince, null);
});

test("run receipt: a stop in flight takes precedence over delayed submission data", async () => {
  for (const lost of [true, false]) {
    const ui = fixture();
    await ui.login();
    const send = ui.render().onSend("first", []);
    ui.render().onCancel();
    await flush();
    const since = ui.render().unresolvedSince;
    const before = ui.calls.length;
    if (lost) ui.runs[0].reject(new Error("lost"));
    else ui.runs[0].resolve({ taskId: "task-1", conversation: { id: "A", title: "obsolete" } });
    assert.equal(await send, false);
    assert.equal(ui.render().unresolvedReason, "cancel_requested");
    assert.equal(ui.render().unresolvedSince, since);
    assert.notEqual(ui.render().conversation.title, "obsolete");
    assert.equal(ui.calls.length, before);
  }
});

test("run receipt: a delayed valid older acknowledgement cannot clear the next draft", async () => {
  const ui = fixture();
  await ui.login();
  const send = ui.render().onSend("first", []);
  ui.emit({ conversationId: "A", taskId: "task-1", kind: "completed" });
  const next = ui.render().onSend("second", []);
  ui.runs[0].resolve({ taskId: "task-1", conversation: { id: "A", title: "obsolete" } });
  assert.equal(await send, false);
  assert.equal(ui.render().activeTaskId, "task-2");
  assert.notEqual(ui.render().conversation.title, "obsolete");
  ui.runs[1].resolve({ taskId: "task-2" });
  assert.equal(await next, true);
});

test("run receipt: refusal cannot remove a host replacement sharing the local placeholder ID", async () => {
  const ui = fixture();
  await ui.login();
  ui.setRunHttpStatus(413);
  const send = ui.render().onSend("first", []);
  ui.emit({ conversationId: "A", messages: [{ id: "task-1-user", content: { text: "host" } }] }, "messages_replaced");
  assert.equal(await send, false);
  await flush();
  assert.equal(ui.render().messages[0].content.text, "host");
});

test("run receipt: a lost creation response does not infer a run, issue a follow-up or clear a draft", async () => {
  const ui = fixture();
  await ui.login();
  ui.draft();
  const created = Promise.withResolvers<unknown>();
  ui.setCreation(created.promise);
  const before = ui.calls.length;
  const send = ui.render().onSend("first", []);
  created.reject(new Error("lost creation response"));
  assert.equal(await send, false);
  assert.deepEqual(ui.calls.slice(before), ["/conversations"]);
  assert.equal(ui.render().conversation.id, "");
  assert.equal(ui.render().unresolvedSince, null);
  assert.equal(ui.render().activeTaskId, null);
  assert.equal(ui.runs.length, 0);
});

const syntheticPath = '/workspace/demo/标题 "🙂".txt';
const pane = (ui: ReturnType<typeof fixture>) => ui.render("ContextPane");

const demoFolder = "/workspace/demo";
function childEntry(name: string, isDirectory = false, parent = demoFolder) {
  return { name, path: parent + "/" + name, isDirectory };
}
function selectListed(view: ReturnType<typeof pane>, path: string) {
  const item = view.workspaceItems.find((entry: { path: string }) => entry.path === path);
  assert.ok(item, "expected a visible fixture row: " + path);
  view.onWorkspaceItem(item);
}

async function editor(omitEncoder = false) {
  const ui = fixture(omitEncoder);
  // Exercise the actual path and current-list checks even in older editor tests.
  ui.setRoot({ path: demoFolder, items: [
    childEntry(syntheticPath.slice(demoFolder.length + 1)), childEntry("slow"), childEntry("second.txt"),
    childEntry("first", true), childEntry("second", true), childEntry("selected", true),
  ] }, demoFolder);
  await ui.login();
  selectListed(pane(ui), syntheticPath);
  assert.equal(ui.files.length, 1);
  assert.equal(ui.files[0].method, "GET");
  assert.equal(JSON.stringify(ui.files[0].query), JSON.stringify({ path: syntheticPath, maxChars: 64_000 }));
  ui.files[0].reply.resolve({ content: "original" });
  await flush();
  assert.equal(pane(ui).workspaceDirty, false);
  return ui;
}

test("workspace budget: block a single excess JSON byte, keep the text, never auto-save on shortening", async () => {
  const ui = await editor();
  const room = limits.httpRequestBodyBytes - inspectWrite(syntheticPath, "").jsonUtf8Bytes;
  const content = "a".repeat(room + 1);
  const before = ui.calls.length;
  pane(ui).onWorkspaceContent(content);
  pane(ui).onWorkspaceSave();
  await flush();
  assert.equal(ui.calls.length, before);
  assert.equal(pane(ui).workspaceDirty, true);
  assert.equal(pane(ui).workspaceContent, content);
  assert.equal(pane(ui).workspaceWriteUsage.jsonUtf8Bytes, limits.httpRequestBodyBytes + 1);
  assert.equal(pane(ui).workspaceWriteUsage.allowed, false);
  pane(ui).onWorkspaceContent(content.slice(1));
  assert.equal(pane(ui).workspaceWriteUsage.allowed, true);
  assert.equal(ui.calls.length, before);
  pane(ui).onWorkspaceSave();
  assert.deepEqual(ui.calls.slice(before), ["/workspaces/file"]);
  assert.deepEqual(ui.methods.slice(before), ["PUT"]);
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceDirty, false);
  assert.equal(pane(ui).workspaceWriteUsage, null);
});

test("workspace budget: measured path, escaping, empty content and exact limit match api.ts's actual UTF-8 body", async () => {
  const source = readFileSync(new URL("../src/api.ts", import.meta.url), "utf8");
  const compiled = ts.transpileModule(source, { compilerOptions: {
    target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS,
  } }).outputText;
  const transport: any = {};
  const wire: string[] = [];
  runInNewContext(compiled, {
    exports: transport, URL, window: { location: { origin: "https://fixture.invalid" } },
    fetch: async (url: URL, options: { method: string; body: string }) => {
      assert.equal(url.pathname, "/webchat/api/workspaces/file");
      assert.equal(options.method, "PUT");
      wire.push(options.body);
      return { ok: true, text: async () => '{"saved":true}' };
    },
  });
  const room = limits.httpRequestBodyBytes - inspectWrite(syntheticPath, "").jsonUtf8Bytes;
  for (const content of ["", '汉🙂"\\\n\t\0', "\ud800\udc00", "\\ud800", "\ufffd", "?", "a".repeat(room - 1), "a".repeat(room)]) {
    const ui = await editor();
    pane(ui).onWorkspaceContent(content);
    const panel = pane(ui);
    const measured = panel.workspaceWriteUsage;
    const oracle = inspectWrite(syntheticPath, content);
    assert.equal(measured.jsonUtf8Bytes, oracle.jsonUtf8Bytes);
    assert.equal(measured.contentUtf16Units, oracle.contentUtf16Units);
    assert.equal(measured.allowed, true);
    panel.onWorkspaceSave();
    assert.equal(ui.files.length, 2);
    const file = ui.files[1];
    assert.equal(file.method, "PUT");
    file.reply.resolve(await transport.request("/workspaces/file", file));
    await flush();
    const json = wire.at(-1)!;
    assert.equal(json, JSON.stringify({ path: syntheticPath, content, append: false }));
    assert.equal(new TextEncoder().encode(json).byteLength, measured.jsonUtf8Bytes);
  }
});

test("workspace budget: multibyte, escapes and the separate UTF-16 boundary never issue an oversized PUT", async () => {
  const ui = await editor();
  const exact = "🙂".repeat(limits.fileWriteUtf16Units / 2);
  const before = ui.calls.length;
  for (const content of ["汉".repeat(700_000), "\n".repeat(1_048_576),
    exact.slice(0, -2) + "x", exact, exact + "x"]) {
    pane(ui).onWorkspaceContent(content);
    const usage = pane(ui).workspaceWriteUsage;
    const oracle = inspectWrite(syntheticPath, content);
    assert.equal(usage.contentUtf16Units, oracle.contentUtf16Units);
    assert.equal(usage.jsonUtf8Bytes, oracle.jsonUtf8Bytes);
    assert.equal(usage.allowed, false);
    pane(ui).onWorkspaceSave();
    await flush();
    assert.equal(ui.calls.length, before);
    assert.equal(pane(ui).workspaceDirty, true);
    assert.equal(pane(ui).workspaceContent, content);
  }
});

test("workspace budget: failed byte measurement is not zero and cannot enable save", async () => {
  const ui = await editor(true);
  const before = ui.calls.length;
  pane(ui).onWorkspaceContent("preserve");
  pane(ui).onWorkspaceSave();
  await flush();
  assert.equal(ui.calls.length, before);
  assert.equal(pane(ui).workspaceWriteUsage.jsonUtf8Bytes, null);
  assert.equal(pane(ui).workspaceWriteUsage.allowed, false);
  assert.equal(pane(ui).workspaceContent, "preserve");
  assert.equal(pane(ui).workspaceDirty, true);
});

test("workspace budget: sizing a file does not block a separate chat request or mutate its task", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("汉".repeat(700_000));
  assert.equal(pane(ui).workspaceWriteUsage.allowed, false);
  const send = ui.render().onSend("normal chat", []);
  ui.runs[0].resolve({ taskId: "task-1" });
  assert.equal(await send, true);
  await flush();
  assert.equal(ui.render().activeTaskId, "task-1");
  assert.equal(pane(ui).workspaceDirty, true);
  assert.equal(ui.files.length, 1);
});

const otherPath = "/workspace/demo/second.txt";
function selectFile(ui: ReturnType<typeof fixture>, path: string) {
  selectListed(pane(ui), path);
}

test("workspace reads: slow success or failure cannot replace a newer file or raise a stale error", async () => {
  for (const fail of [false, true]) {
    const ui = await editor();
    selectFile(ui, "/workspace/demo/slow");
    selectFile(ui, otherPath);
    ui.files[2].reply.resolve({ content: "second" });
    await flush();
    if (fail) ui.files[1].reply.reject(new Error("old failure"));
    else ui.files[1].reply.resolve({ content: "slow" });
    await flush();
    assert.equal(pane(ui).workspaceFilePath, otherPath);
    assert.equal(pane(ui).workspaceContent, "second");
    assert.equal(pane(ui).workspaceDirty, false);
    assert.equal(pane(ui).workspaceFileIssue, "");
    assert.equal(ui.render().globalError, "");
    assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET", "GET"]);
  }
});

test("workspace reads: ask before discarding a dirty file, even on re-open or with an old callback", async () => {
  const ui = await editor();
  const old = pane(ui);
  old.onWorkspaceContent("do not lose");
  const before = ui.calls.length;
  for (const path of [syntheticPath, otherPath]) {
    selectListed(old, path);
  }
  await flush();
  assert.equal(ui.calls.length, before);
  assert.equal(ui.confirmations.length, 2);
  assert.match(ui.confirmations[0], /未保存.*放弃/);
  assert.doesNotMatch(ui.confirmations[0], /do not lose|workspace|second\.txt/);
  assert.equal(pane(ui).workspaceFilePath, syntheticPath);
  assert.equal(pane(ui).workspaceContent, "do not lose");
  assert.equal(pane(ui).workspaceDirty, true);
});

test("workspace reads: a confirmed switch applies only a string payload, including an empty file", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("preserve");
  ui.allowDiscard(true);
  for (const value of [null, {}, { content: null }, { content: 7 }, { content: [] }, new Error("failed")]) {
    selectFile(ui, otherPath);
    const pending = ui.files.at(-1)!.reply;
    if (value instanceof Error) pending.reject(value);
    else pending.resolve(value);
    await flush();
    const panel = pane(ui);
    assert.equal(panel.workspaceFilePath, syntheticPath);
    assert.equal(panel.workspaceContent, "preserve");
    assert.equal(panel.workspaceDirty, true);
    assert.ok(panel.workspaceWriteUsage.allowed);
    assert.match(panel.workspaceFileIssue, /编辑器内容未变/);
    assert.equal(ui.render().globalError, "");
  }
  selectFile(ui, otherPath);
  assert.equal(pane(ui).workspaceContent, "preserve");
  ui.files.at(-1)!.reply.resolve({ content: "" });
  await flush();
  assert.equal(pane(ui).workspaceFilePath, otherPath);
  assert.equal(pane(ui).workspaceContent, "");
  assert.equal(pane(ui).workspaceDirty, false);
  assert.equal(pane(ui).workspaceFileIssue, "");
  assert.equal(ui.confirmations.length, 7);
  assert.ok(ui.files.every(file => file.method === "GET"));
});

test("workspace reads: editing while a read is pending revokes the old discard decision", async () => {
  for (const wasDirty of [false, true]) {
    const ui = await editor();
    if (wasDirty) pane(ui).onWorkspaceContent("old");
    ui.allowDiscard(true);
    selectFile(ui, otherPath);
    pane(ui).onWorkspaceContent("newer draft");
    ui.files[1].reply.resolve({ content: "other" });
    await flush();
    assert.equal(pane(ui).workspaceContent, "newer draft");
    assert.equal(pane(ui).workspaceFilePath, syntheticPath);
    assert.equal(pane(ui).workspaceDirty, true);
    assert.equal(ui.confirmations.length, Number(wasDirty));
    assert.equal(ui.files.length, 2);
  }
});

test("workspace reads: a textarea callback captured before reopening the same path cannot edit its replacement", async () => {
  const ui = await editor();
  const old = pane(ui);
  selectFile(ui, syntheticPath);
  ui.files[1].reply.resolve({ content: "reloaded" });
  await flush();
  old.onWorkspaceContent("obsolete");
  assert.equal(pane(ui).workspaceContent, "reloaded");
  assert.equal(pane(ui).workspaceDirty, false);
  const now = pane(ui);
  now.onWorkspaceContent("one");
  now.onWorkspaceContent("two");
  assert.equal(pane(ui).workspaceContent, "two");
});

test("workspace reads: explicit folder navigation wins over a pending file and an older directory reply", async () => {
  const ui = await editor();
  selectFile(ui, otherPath);
  const first = demoFolder + "/first", second = demoFolder + "/second";
  for (const path of [first, second]) selectListed(pane(ui), path);
  ui.listings[1].resolve({ path: second, items: [childEntry("new", false, second)] });
  await flush();
  ui.files[1].reply.resolve({ content: "obsolete" });
  ui.listings[0].resolve({ path: first, items: [childEntry("old", false, first)] });
  await flush();
  assert.equal(pane(ui).workspacePath, second);
  assert.equal(pane(ui).workspaceItems[0].name, "new");
  assert.equal(pane(ui).workspaceFilePath, syntheticPath);
  assert.equal(pane(ui).workspaceContent, "original");
});

test("workspace reads: a background change cannot supersede a foreground folder choice", async () => {
  const ui = await editor();
  const first = demoFolder + "/first", second = first + "/second";
  selectListed(pane(ui), first);
  ui.listings[0].resolve({ path: first, items: [childEntry("second", true, first)] });
  await flush();
  selectListed(pane(ui), second);
  ui.emit({ path: first }, "workspace_changed");
  assert.equal(ui.listings.length, 2);
  ui.listings[1].resolve({ path: second, items: [] });
  await flush();
  assert.equal(pane(ui).workspacePath, second);
  ui.emit({ path: second }, "workspace_changed");
  assert.equal(ui.listings.length, 3);
  ui.listings[2].resolve({ path: second, items: [childEntry("fresh", false, second)] });
  await flush();
  assert.equal(pane(ui).workspaceItems[0].name, "fresh");
});

test("workspace reads: later background changes replace older refreshes, not user choices", async () => {
  const ui = await editor();
  const path = demoFolder + "/selected";
  selectListed(pane(ui), path);
  ui.listings[0].resolve({ path, items: [] });
  await flush();
  ui.emit({ path }, "workspace_changed");
  ui.emit({ path }, "workspace_changed");
  assert.equal(ui.listings.length, 3);
  ui.listings[2].resolve({ path, items: [childEntry("last", false, path)] });
  await flush();
  ui.listings[1].resolve({ path, items: [childEntry("stale", false, path)] });
  await flush();
  assert.equal(pane(ui).workspaceItems[0].name, "last");
  assert.equal(pane(ui).workspaceContent, "original");
});

test("workspace saves: synchronous duplicate clicks and file switches cannot overlap a PUT", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("one");
  const old = pane(ui);
  const before = ui.calls.length;
  old.onWorkspaceSave();
  old.onWorkspaceSave();
  pane(ui).onWorkspaceSave();
  selectFile(ui, otherPath);
  assert.deepEqual(ui.calls.slice(before), ["/workspaces/file"]);
  assert.deepEqual(ui.methods.slice(before), ["PUT"]);
  assert.equal(ui.confirmations.length, 0);
  assert.equal(pane(ui).workspaceSaveStatus, "saving");
  assert.equal(pane(ui).workspaceDirty, true);
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceSaveStatus, "saved");
  assert.equal(pane(ui).workspaceDirty, false);
  old.onWorkspaceSave();
  assert.equal(ui.files.length, 2);
  pane(ui).onWorkspaceContent("two");
  assert.equal(pane(ui).workspaceSaveStatus, "idle");
  assert.equal(pane(ui).workspaceDirty, true);
});

test("workspace saves: only boolean saved=true for the unchanged revision can mark it clean", async () => {
  const failures = [null, {}, "OK", true, { saved: false }, { saved: 1 }, { saved: "true" }, new Error("lost")];
  for (const receipt of failures) {
    const ui = await editor();
    pane(ui).onWorkspaceContent("hold");
    const before = ui.calls.length;
    pane(ui).onWorkspaceSave();
    if (receipt instanceof Error) ui.files[1].reply.reject(receipt);
    else ui.files[1].reply.resolve(receipt);
    await flush();
    const panel = pane(ui);
    assert.equal(panel.workspaceDirty, true);
    assert.equal(panel.workspaceContent, "hold");
    assert.equal(panel.workspaceSaveStatus, "uncertain");
    assert.equal(ui.render().globalError, "");
    assert.deepEqual(ui.methods.slice(before), ["PUT"]);
    assert.equal(ui.confirmations.length, 0);
    panel.onWorkspaceSave();
    assert.equal(ui.confirmations.length, 1);
    assert.match(ui.confirmations[0], /上次保存.*核对.*覆盖/);
    assert.doesNotMatch(ui.confirmations[0], /hold|workspace|标题/);
    assert.deepEqual(ui.methods.slice(before), ["PUT"]);
    assert.equal(pane(ui).workspaceSaveStatus, "uncertain");
  }
});

test("workspace saves: newer edits survive an earlier positive receipt, including typing back the same text", async () => {
  for (const newer of ["v2", "v1", "汉".repeat(700_000)]) {
    const ui = await editor();
    pane(ui).onWorkspaceContent("v1");
    const before = ui.calls.length;
    pane(ui).onWorkspaceSave();
    pane(ui).onWorkspaceContent("intermediate");
    pane(ui).onWorkspaceContent(newer);
    pane(ui).onWorkspaceSave();
    assert.deepEqual(ui.methods.slice(before), ["PUT"]);
    ui.files[1].reply.resolve({ saved: true });
    await flush();
    assert.equal(pane(ui).workspaceContent, newer);
    assert.equal(pane(ui).workspaceDirty, true);
    assert.equal(pane(ui).workspaceSaveStatus, "newer");
    assert.deepEqual(ui.methods.slice(before), ["PUT"]);
    pane(ui).onWorkspaceSave();
    if (newer.length === 700_000) {
      assert.equal(pane(ui).workspaceWriteUsage.allowed, false);
      assert.deepEqual(ui.methods.slice(before), ["PUT"]);
    } else {
      assert.equal(ui.files.length, 3);
      assert.equal((ui.files[2].body as { content: string }).content, newer);
      ui.files[2].reply.resolve({ saved: true });
      await flush();
      assert.equal(pane(ui).workspaceDirty, false);
      assert.equal(pane(ui).workspaceSaveStatus, "saved");
    }
  }
});

test("workspace saves: an unknown outcome follows edits until a manually confirmed replacement succeeds", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("first");
  const old = pane(ui);
  old.onWorkspaceSave();
  pane(ui).onWorkspaceContent("second");
  ui.files[1].reply.reject(new Error("response missing"));
  await flush();
  assert.equal(pane(ui).workspaceSaveStatus, "uncertain");
  pane(ui).onWorkspaceContent("updated");
  old.onWorkspaceSave();
  assert.equal(ui.confirmations.length, 0);
  assert.equal(pane(ui).workspaceSaveStatus, "uncertain");
  assert.equal(ui.files.length, 2);
  ui.allowDiscard(true);
  const now = pane(ui);
  now.onWorkspaceSave();
  now.onWorkspaceSave();
  assert.equal(ui.confirmations.length, 1);
  assert.equal(ui.files.length, 3);
  assert.equal(ui.files[2].method, "PUT");
  assert.equal(JSON.stringify(ui.files[2].body), JSON.stringify({
    path: syntheticPath, content: "updated", append: false,
  }));
  ui.files[2].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceDirty, false);
  assert.equal(pane(ui).workspaceSaveStatus, "saved");
});

test("workspace saves: a failed switch preserves uncertainty; only a valid explicit switch resets it", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("first");
  const old = pane(ui);
  old.onWorkspaceSave();
  ui.files[1].reply.resolve({});
  await flush();
  ui.allowDiscard(true);
  selectFile(ui, otherPath);
  ui.files[2].reply.reject(new Error("unavailable"));
  await flush();
  assert.equal(pane(ui).workspaceSaveStatus, "uncertain");
  assert.equal(pane(ui).workspaceContent, "first");
  selectFile(ui, otherPath);
  ui.files[3].reply.resolve({ content: "different" });
  await flush();
  assert.equal(pane(ui).workspaceSaveStatus, "idle");
  assert.equal(pane(ui).workspaceContent, "different");
  assert.equal(pane(ui).workspaceDirty, false);
  old.onWorkspaceSave();
  assert.equal(ui.files.length, 4);
});

test("workspace saves: stale callbacks cannot bypass the new revision's size gate or target a reopened file", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("original draft");
  const stale = pane(ui);
  pane(ui).onWorkspaceContent("汉".repeat(700_000));
  stale.onWorkspaceSave();
  assert.equal(ui.files.length, 1);
  ui.allowDiscard(true);
  selectFile(ui, syntheticPath);
  ui.files[1].reply.resolve({ content: "on disk" });
  await flush();
  pane(ui).onWorkspaceContent("new draft");
  stale.onWorkspaceSave();
  assert.equal(ui.files.length, 2);
  assert.equal(pane(ui).workspaceContent, "new draft");
  assert.equal(pane(ui).workspaceDirty, true);
});

const rootEntry = (name: string, path: string) => ({ name, path, isDirectory: true, size: 0 });
async function rootView(items: unknown[]) {
  const ui = fixture();
  ui.setRoot({ path: "/workspace", items });
  await ui.login();
  assert.deepEqual(ui.listedPaths, ["/workspace"]);
  return ui;
}

test("workspace roots: guest aliases and nested paths never target another registration or bind a draft", async () => {
  for (const entries of [
    [rootEntry("alias", "/workspace/demo"), rootEntry("demo", "/workspace/other")],
    [rootEntry("child", "/workspace/parent/child"), rootEntry("parent", "/workspace/elsewhere")],
  ]) {
    const ui = await rootView(entries);
    const before = ui.calls.length;
    const panel = pane(ui);
    for (const row of panel.workspaceItems) panel.onWorkspaceItem(row);
    assert.equal(ui.calls.length, before);
    assert.equal(pane(ui).workspacePath, "/workspace");
    assert.equal(ui.files.length, 0);
    ui.draft();
    const send = ui.render().onSend("unbound", []);
    await flush();
    assert.deepEqual(ui.createdWorkspaces, [undefined]);
    ui.runs[0].resolve({ taskId: "task-1" });
    await send;
  }
});

test("workspace roots: guest shared locations and reserved roots are visible but never rewritten or queried", async () => {
  const ui = await rootView([
    rootEntry("shared", "/sdcard/Download/opaque"),
    rootEntry("storage", "/sdcard"),
    rootEntry("sdcard", "/workspace/sdcard"),
    rootEntry("reserved", "/workspace/sdcard/child"),
  ]);
  const panel = pane(ui);
  assert.equal(panel.workspaceItems.length, 4);
  const before = ui.calls.length;
  for (const row of panel.workspaceItems) panel.onWorkspaceItem(row);
  assert.equal(ui.calls.length, before);
  assert.equal(panel.workspaceItems[0].rootStatus, "shared");
  assert.equal(panel.workspaceItems[1].rootStatus, "shared");
  assert.equal(panel.workspaceItems[2].rootStatus, "reserved");
  assert.equal(panel.workspaceItems[3].rootStatus, "reserved");
});

test("workspace roots: matching names, Unicode, a project named sdcard-docs and a child named sdcard still work", async () => {
  for (const name of ["演示_2.0-甲", "sdcard-docs", "SDCard", "a".repeat(64)]) {
    const path = "/workspace/" + name;
    const ui = await rootView([rootEntry(name, path)]);
    const root = pane(ui);
    assert.equal(root.workspaceItems[0].rootStatus, "ready");
    root.onWorkspaceItem(root.workspaceItems[0]);
    assert.deepEqual(ui.listedPaths, ["/workspace", path]);
    const childPath = path + "/sdcard";
    ui.listings[0].resolve({ path, items: [rootEntry("sdcard", childPath)] });
    await flush();
    const child = pane(ui);
    assert.equal(child.workspaceItems[0].rootStatus, undefined);
    child.onWorkspaceItem(child.workspaceItems[0]);
    assert.deepEqual(ui.listedPaths, ["/workspace", path, childPath]);
    const leaf = childPath + "/文 +%2F.txt";
    ui.listings[1].resolve({ path: childPath, items: [{ name: "文 +%2F.txt", path: leaf, isDirectory: false }] });
    await flush();
    pane(ui).onWorkspaceItem(pane(ui).workspaceItems[0]);
    assert.equal((ui.files[0].query as { path: string }).path, leaf);
    ui.files[0].reply.resolve({ content: "text" });
    await flush();
    assert.equal(pane(ui).workspaceFilePath, leaf);
    ui.draft();
    const send = ui.render().onSend("bound", []);
    await flush();
    assert.deepEqual(ui.createdWorkspaces, [path]);
    ui.runs[0].resolve({ taskId: "task-1" });
    await send;
  }
});

test("workspace roots: duplicate names or guest paths cannot turn one row into another", async () => {
  for (const entries of [
    [rootEntry("demo", "/workspace/demo"), rootEntry("demo", "/workspace/other")],
    [rootEntry("demo", "/workspace/demo"), rootEntry("alias", "/workspace/demo")],
  ]) {
    const ui = await rootView([...entries, rootEntry("ok", "/workspace/ok")]);
    const panel = pane(ui);
    const before = ui.calls.length;
    for (const row of panel.workspaceItems.slice(0, 2)) {
      panel.onWorkspaceItem(row);
      assert.equal(row.rootStatus, "duplicate");
    }
    assert.equal(ui.calls.length, before);
    assert.equal(panel.workspaceItems[2].rootStatus, "ready");
  }
});

test("workspace roots: malformed or unstable rows cannot be mistaken for a directory or a file", async () => {
  const ui = await rootView([
    null, "invalid", {}, { name: 1, path: "/workspace/1", isDirectory: true },
    { name: "file", path: "/workspace/file", isDirectory: false },
    { name: "dir", path: "/workspace/dir", isDirectory: "true" },
    { name: "x", path: "/workspace/y", isDirectory: true, rootStatus: "ready" },
    ...["bad name", "_bad", "a".repeat(65), "𐐀", "bad\nname", "é\u0301"].map(name => rootEntry(name, "/workspace/" + name)),
    ...["/workspaceX/a", "/workspace/a/", "/workspace/a ", "/workspace//a", "/workspace/./a",
      "/workspace/a/../b", "/workspace/a\\b", "/workspace/%61", "/workspace/A", "/sdcard2/a"].map(
      (path, index) => rootEntry("row" + index, path)),
  ]);
  const panel = pane(ui);
  const before = ui.calls.length;
  for (const row of panel.workspaceItems) {
    assert.ok(row && typeof row.name === "string" && row.name);
    assert.notEqual(row.rootStatus, "ready");
    panel.onWorkspaceItem(row);
  }
  assert.equal(ui.calls.length, before);
  assert.equal(ui.files.length, 0);
});

test("workspace roots: invalid root envelopes clear stale controls and do not report an empty workspace", async () => {
  for (const payload of [null, {}, { path: "/workspace", items: "bad" },
    { path: "/workspace/other", items: [rootEntry("other", "/workspace/other")] }]) {
    const ui = await rootView([rootEntry("demo", "/workspace/demo")]);
    const old = pane(ui);
    old.onWorkspaceRefresh();
    ui.listings[0].resolve(payload);
    await flush();
    const panel = pane(ui);
    assert.equal(panel.workspacePath, "/workspace");
    assert.equal(panel.workspaceItems.length, 0);
    assert.match(panel.workspaceListIssue, /无法核对项目列表/);
    const before = ui.calls.length;
    old.onWorkspaceItem(old.workspaceItems[0]);
    assert.equal(ui.calls.length, before);
  }
});

test("workspace roots: stale callbacks and copied rows cannot reuse a previously matching project", async () => {
  const ui = await rootView([rootEntry("demo", "/workspace/demo")]);
  const old = pane(ui);
  const row = old.workspaceItems[0];
  old.onWorkspaceRefresh();
  ui.listings[0].resolve({ path: "/workspace", items: [rootEntry("demo", "/workspace/renamed")] });
  await flush();
  const current = pane(ui);
  const before = ui.calls.length;
  old.onWorkspaceItem(row);
  current.onWorkspaceItem(row);
  current.onWorkspaceItem({ ...row });
  assert.equal(ui.calls.length, before);
  assert.equal(current.workspaceItems[0].rootStatus, "alias");
});

test("workspace roots: a failed refresh invalidates prior clicks; a later explicit refresh restores matching rows", async () => {
  const row = rootEntry("demo", "/workspace/demo");
  const ui = await rootView([row]);
  const old = pane(ui);
  old.onWorkspaceRefresh();
  ui.listings[0].reject(new Error("synthetic failure"));
  await flush();
  const broken = pane(ui);
  assert.match(broken.workspaceListIssue, /无法核对项目列表/);
  assert.equal(broken.workspaceItems.length, 0);
  old.onWorkspaceItem(old.workspaceItems[0]);
  assert.deepEqual(ui.listedPaths, ["/workspace", "/workspace"]);
  broken.onWorkspaceRefresh();
  ui.listings[1].resolve({ path: "/workspace", items: [row] });
  await flush();
  assert.equal(pane(ui).workspaceListIssue, "");
  pane(ui).onWorkspaceItem(pane(ui).workspaceItems[0]);
  assert.deepEqual(ui.listedPaths, ["/workspace", "/workspace", "/workspace", "/workspace/demo"]);
  ui.listings[2].resolve({ path: "/workspace/demo", items: [] });
  await flush();
});

test("workspace roots: existing non-root shared listings are not reinterpreted or granted new routes", async () => {
  // Synthetic starting view to isolate the non-root branch. The old native
  // bootstrap actually starts at /workspace; this does not add a route to it.
  const ui = fixture();
  const path = "/workspace/sdcard/Download";
  const file = path + "/合法 +%2F.txt";
  ui.setRoot({ path, items: [{ name: "合法 +%2F.txt", path: file, isDirectory: false }] }, path);
  await ui.login();
  const current = pane(ui);
  assert.equal(current.workspaceItems[0].rootStatus, undefined);
  current.onWorkspaceItem(current.workspaceItems[0]);
  assert.deepEqual(ui.listedPaths, [path]);
  assert.equal(ui.files.length, 1);
  assert.equal(ui.files[0].method, "GET");
  assert.equal((ui.files[0].query as { path: string }).path, file);
  ui.files[0].reply.resolve({ content: "shared" });
  await flush();
  assert.equal(pane(ui).workspaceFilePath, file);
});

test("workspace roots: no case folding, Unicode normalization, slash trimming or percent decoding", async () => {
  for (const [name, path] of [["demo", "/workspace/Demo"], ["é", "/workspace/e\u0301"],
    ["demo", "/workspace/demo/"], ["demo", "/workspace/%64emo"], ["demo", "/workspace/demo "]]) {
    const ui = await rootView([rootEntry(name, path)]);
    const panel = pane(ui);
    const before = ui.calls.length;
    panel.onWorkspaceItem(panel.workspaceItems[0]);
    assert.equal(ui.calls.length, before);
    assert.notEqual(panel.workspaceItems[0].rootStatus, "ready");
  }
});

async function childView(items: unknown[]) {
  const ui = await rootView([rootEntry("demo", demoFolder)]);
  selectListed(pane(ui), demoFolder);
  ui.listings[0].resolve({ path: demoFolder, items });
  await flush();
  assert.equal(pane(ui).workspacePath, demoFolder);
  return ui;
}

test("workspace children: trailing whitespace cannot select the trimmed sibling or open a directory", async () => {
  const rows = [" ", "\t", "\u00a0", "\u3000", "\u001c", "\n"].flatMap((space, i) => [
    childEntry("notes" + i + ".txt" + space), childEntry("dir" + i + space, true),
  ]);
  const exact = childEntry("notes0.txt");
  const ui = await childView([...rows, exact]);
  const before = ui.calls.length;
  for (const row of rows) selectListed(pane(ui), row.path);
  assert.equal(ui.calls.length, before);
  assert.equal(ui.files.length, 0);
  assert.equal(pane(ui).workspaceFilePath, null);
  selectListed(pane(ui), exact.path);
  assert.equal(ui.files.length, 1);
  assert.equal((ui.files[0].query as { path: string }).path, exact.path);
  ui.files[0].reply.resolve({ content: "exact" });
  await flush();
  assert.equal(pane(ui).workspaceFilePath, exact.path);
});

test("workspace children: a literal backslash is not a nested path; real nested choices still work", async () => {
  const ui = await childView([childEntry("docs\\notes.txt"), childEntry("docs\\next", true), childEntry("docs", true)]);
  const before = ui.calls.length;
  for (const item of pane(ui).workspaceItems.slice(0, 2)) pane(ui).onWorkspaceItem(item);
  assert.equal(ui.calls.length, before);
  const folder = demoFolder + "/docs";
  selectListed(pane(ui), folder);
  assert.deepEqual(ui.listedPaths, ["/workspace", demoFolder, folder]);
  const file = childEntry("notes.txt", false, folder);
  ui.listings[1].resolve({ path: folder, items: [file] });
  await flush();
  selectListed(pane(ui), file.path);
  assert.equal((ui.files[0].query as { path: string }).path, file.path);
  ui.files[0].reply.resolve({ content: "nested" });
  await flush();
  assert.equal(pane(ui).workspaceContent, "nested");
});

test("workspace children: name, immediate parent and raw path must all match without repair", async () => {
  const rows = [
    { name: "a", path: "/workspace/demox/a" }, { name: "b", path: "/workspace/other/b" },
    { name: "c", path: "/workspace/sdcard/c" }, { name: "d", path: "/sdcard/d" },
    { name: "e", path: demoFolder + "/sub/e" }, { name: "f", path: demoFolder + "/F" },
    { name: "g", path: demoFolder + "/g/" }, { name: "h", path: demoFolder + "//h" },
    { name: "i", path: demoFolder + "/./i" }, { name: "j", path: demoFolder + "/../j" },
    { name: "k", path: demoFolder + "/%6B" }, { name: "é", path: demoFolder + "/e\u0301" },
    { name: "name", path: demoFolder + "/other" }, { name: "p ", path: demoFolder + "/p" },
  ].map((row, i) => ({ ...row, isDirectory: i % 2 === 0, childStatus: "ready" }));
  const ui = await childView(rows);
  const before = ui.calls.length;
  for (const row of pane(ui).workspaceItems) pane(ui).onWorkspaceItem(row);
  assert.equal(ui.calls.length, before);
  assert.equal(pane(ui).workspacePath, demoFolder);
  assert.equal(pane(ui).workspaceFilePath, null);
});

test("workspace children: malformed entries, dot segments and non-scalar names stay unavailable", async () => {
  const ui = await childView([
    null, [], "not a row", {}, { name: "bad" }, { ...childEntry("one"), isDirectory: "false" },
    { ...childEntry("two"), name: 2 }, { ...childEntry("three"), path: false },
    ...["", ".", "..", "one/two", "a\u0000b", "\ud800", "x\udc00y"].map(name => childEntry(name)),
  ]);
  const before = ui.calls.length;
  for (const row of pane(ui).workspaceItems) {
    assert.ok(row && typeof row.name === "string" && row.name);
    pane(ui).onWorkspaceItem(row);
    assert.notEqual(row.childStatus, "ready");
  }
  assert.equal(ui.calls.length, before);
  assert.equal(ui.files.length, 0);
});

test("workspace children: ambiguous rows cannot switch, overwrite or prompt away a dirty editor", async () => {
  const ui = await childView([
    childEntry("current"), childEntry("current "), childEntry("same"), childEntry("same", true),
    childEntry("collision"), { ...childEntry("collision"), name: "other" },
    childEntry("dup"), { ...childEntry("dup"), path: demoFolder + "/elsewhere" },
  ]);
  selectListed(pane(ui), demoFolder + "/current");
  ui.files[0].reply.resolve({ content: "disk" });
  await flush();
  pane(ui).onWorkspaceContent("keep this");
  ui.allowDiscard(true);
  const before = ui.calls.length;
  for (const row of pane(ui).workspaceItems.slice(1)) pane(ui).onWorkspaceItem(row);
  assert.equal(ui.calls.length, before);
  assert.equal(ui.confirmations.length, 0);
  assert.equal(pane(ui).workspaceContent, "keep this");
  assert.equal(pane(ui).workspaceDirty, true);
  assert.equal(pane(ui).workspaceFilePath, demoFolder + "/current");
  assert.deepEqual(ui.files.map(file => file.method), ["GET"]);
});

test("workspace children: an old selection, copied item or injected direction cannot bypass the current list", async () => {
  const row = childEntry("notes.txt");
  const ui = await childView([row]);
  const old = pane(ui);
  const prior = old.workspaceItems[0];
  old.onWorkspaceRefresh();
  ui.listings[1].resolve({ path: demoFolder, items: [row] });
  await flush();
  const current = pane(ui);
  const before = ui.calls.length;
  old.onWorkspaceItem(prior);
  current.onWorkspaceItem(prior);
  current.onWorkspaceItem({ ...current.workspaceItems[0] });
  current.onWorkspaceItem({ ...row, isDirectory: true, childStatus: "ready" });
  assert.equal(ui.calls.length, before);
  selectListed(current, row.path);
  assert.equal(ui.files.length, 1);
  ui.files[0].reply.resolve({ content: "current" });
  await flush();
  assert.equal(pane(ui).workspaceContent, "current");
});

test("workspace children: a different directory in the reply cannot redirect navigation or bind a draft", async () => {
  const ui = await rootView([rootEntry("demo", demoFolder)]);
  selectListed(pane(ui), demoFolder);
  const redirected = "/workspace/another";
  ui.listings[0].resolve({ path: redirected, items: [childEntry("other", false, redirected)] });
  await flush();
  assert.equal(pane(ui).workspacePath, "/workspace");
  assert.equal(pane(ui).workspaceItems.length, 0);
  assert.match(pane(ui).workspaceListIssue, /无法核对目录/);
  ui.draft();
  const sent = ui.render().onSend("unbound", []);
  await flush();
  assert.deepEqual(ui.createdWorkspaces, [undefined]);
  ui.runs[0].resolve({ taskId: "task-1" });
  await sent;
});

test("workspace children: a failed refresh retires stale rows, preserves the editor and allows manual recovery", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("preserve");
  for (const payload of [null, {}, { path: demoFolder, items: {} }, { path: demoFolder + "/", items: [] },
    { path: "/workspace", items: [] }, new Error("synthetic failure")]) {
    const old = pane(ui);
    const row = old.workspaceItems[0];
    old.onWorkspaceRefresh();
    const pending = ui.listings.at(-1)!;
    if (payload instanceof Error) pending.reject(payload);
    else pending.resolve(payload);
    await flush();
    const current = pane(ui);
    assert.equal(current.workspaceItems.length, 0);
    assert.match(current.workspaceListIssue, /无法核对目录/);
    assert.equal(current.workspacePath, demoFolder);
    assert.equal(current.workspaceContent, "preserve");
    assert.equal(current.workspaceDirty, true);
    const before = ui.calls.length;
    old.onWorkspaceItem(row);
    assert.equal(ui.calls.length, before);
    current.onWorkspaceRefresh();
    ui.listings.at(-1)!.resolve({ path: demoFolder, items: [childEntry("good")] });
    await flush();
    assert.equal(pane(ui).workspaceListIssue, "");
    assert.equal(pane(ui).workspaceItems[0].name, "good");
  }
  assert.equal(ui.files.length, 1);
  assert.equal(ui.confirmations.length, 0);
});

test("workspace children: exact safe names round-trip in GET, download and JSON PUT, without decoding twice", async () => {
  const source = readFileSync(new URL("../src/api.ts", import.meta.url), "utf8");
  const compiled = ts.transpileModule(source, { compilerOptions: {
    target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS,
  } }).outputText;
  const origin = "https://fixture.invalid";
  const transport: any = {};
  const requests: { method: string; path: string | null }[] = [];
  runInNewContext(compiled, { exports: transport, URL, window: { location: { origin } },
    fetch: async (url: URL, options: { method: string; body?: string }) => {
      assert.equal(url.pathname, "/webchat/api/workspaces/file");
      const reading = options.method === "GET";
      requests.push({ method: options.method,
        path: reading ? url.searchParams.get("path") : JSON.parse(options.body!).path });
      return { ok: true, text: async () => reading ? '{"content":"original"}' : '{"saved":true}' };
    },
  });
  const names = [" leading", "two  spaces", "文 +%2F #?&=.txt", "e\u0301", "é", "𐐀.🙂", ".hidden", "...", "sdcard"];
  const ui = await childView(names.map(name => childEntry(name)));
  for (const name of names) {
    const path = demoFolder + "/" + name;
    selectListed(pane(ui), path);
    const read = ui.files.at(-1)!;
    read.reply.resolve(await transport.request("/workspaces/file", read));
    await flush();
    assert.equal(pane(ui).workspaceFilePath, path);
    const download = new URL(transport.workspaceDownloadUrl(pane(ui).workspaceFilePath), origin);
    assert.equal(download.pathname, "/webchat/api/workspaces/download");
    assert.equal(download.searchParams.get("path"), path);
    pane(ui).onWorkspaceContent("new");
    pane(ui).onWorkspaceSave();
    const write = ui.files.at(-1)!;
    write.reply.resolve(await transport.request("/workspaces/file", write));
    await flush();
    assert.deepEqual(requests.slice(-2), [{ method: "GET", path }, { method: "PUT", path }]);
    assert.equal(pane(ui).workspaceDirty, false);
  }
  assert.equal(requests.length, names.length * 2);
});

test("workspace children: a shared logical directory still accepts genuine children but rejects a sibling", async () => {
  // This isolates an existing non-root branch; it does not add a bootstrap route.
  const ui = fixture();
  const path = "/workspace/sdcard/Download";
  const safe = childEntry("合法 +%2F.txt", false, path);
  const other = childEntry("other", false, "/workspace/sdcard/Downloads");
  ui.setRoot({ path, items: [safe, other] }, path);
  await ui.login();
  selectListed(pane(ui), other.path);
  assert.equal(ui.files.length, 0);
  selectListed(pane(ui), safe.path);
  assert.equal(ui.files.length, 1);
  assert.equal((ui.files[0].query as { path: string }).path, safe.path);
  ui.files[0].reply.resolve({ content: "ok" });
  await flush();
  assert.equal(pane(ui).workspaceContent, "ok");
});

test("workspace children: classify each of the 65,536 single UTF-16 suffixes without changing accepted names", async () => {
  // Explicit code-unit ranges, independent of the production property regex.
  // This checks one suffix position, not all possible filenames or Android versions.
  const names = Array.from({ length: 65_536 }, (_, code) => "suffix" + String.fromCharCode(code));
  const ui = await childView(names.map(name => childEntry(name)));
  const rows = pane(ui).workspaceItems;
  assert.equal(rows.length, names.length);
  for (let code = 0; code < names.length; code++) {
    const whitespace = (code >= 9 && code <= 13) || (code >= 28 && code <= 32)
      || code === 0xa0 || code === 0x1680 || (code >= 0x2000 && code <= 0x200a)
      || code === 0x2028 || code === 0x2029 || code === 0x202f || code === 0x205f || code === 0x3000;
    const invalid = code < 32 || (code >= 0x7f && code <= 0x9f) || (code >= 0xd800 && code <= 0xdfff)
      || code === 0x2f;
    const expected = whitespace ? "trailing" : code === 0x5c ? "separator" : invalid ? "invalid" : "ready";
    assert.equal(rows[code].childStatus, expected, "U+" + code.toString(16).padStart(4, "0"));
    if (expected === "ready") {
      assert.equal(rows[code].name, names[code]);
      assert.equal(rows[code].path, demoFolder + "/" + names[code]);
    }
  }
  assert.equal(ui.files.length, 0);
  assert.deepEqual(ui.listedPaths, ["/workspace", demoFolder]);
});

test("workspace children: stale malformed or failed replies never retire a newer valid listing", async () => {
  for (const failed of [true, false]) {
    const ui = await editor();
    const first = demoFolder + "/first", second = demoFolder + "/second";
    selectListed(pane(ui), first);
    selectListed(pane(ui), second);
    const item = childEntry("current", false, second);
    ui.listings[1].resolve({ path: second, items: [item] });
    await flush();
    if (failed) ui.listings[0].reject(new Error("stale"));
    else ui.listings[0].resolve({ path: "/workspace/unexpected", items: [] });
    await flush();
    assert.equal(pane(ui).workspacePath, second);
    assert.equal(pane(ui).workspaceListIssue, "");
    selectListed(pane(ui), item.path);
    assert.equal((ui.files[1].query as { path: string }).path, item.path);
    ui.files[1].reply.resolve({ content: "still available" });
    await flush();
    assert.equal(pane(ui).workspaceContent, "still available");
  }
});

const demoRoot = rootEntry("demo", demoFolder);
const otherRoot = rootEntry("other", "/workspace/other");
const note = childEntry("notes.txt");
async function openNote() {
  const ui = await childView([note]);
  selectListed(pane(ui), note.path);
  ui.files[0].reply.resolve({ content: "on disk" });
  await flush();
  pane(ui).onWorkspaceContent("local draft");
  return ui;
}

async function replyListing(ui: ReturnType<typeof fixture>, path: string, items: unknown[]) {
  assert.equal(ui.listedPaths.at(-1), path);
  ui.listings.at(-1)!.resolve({ path, items });
  await flush();
}
function noTargetSave(ui: ReturnType<typeof fixture>, view = pane(ui)) {
  const before = [ui.calls.length, ui.confirmations.length];
  view.onWorkspaceSave();
  assert.deepEqual([ui.calls.length, ui.confirmations.length], before);
}

test("workspace target: a removed, rebound or unusable root disables both current and captured saves", async () => {
  for (const roots of [[], [otherRoot], [rootEntry("demo", "/workspace/renamed")],
    [rootEntry("demo", "/sdcard/demo")], [rootEntry("demo", "/workspace/container/demo")],
    [demoRoot, rootEntry("alias", demoFolder)]]) {
    const ui = await openNote();
    const old = pane(ui);
    old.onWorkspacePath();
    await replyListing(ui, "/workspace", roots);
    assert.equal(pane(ui).workspaceTargetLost, true);
    noTargetSave(ui, old);
    noTargetSave(ui);
    assert.equal(pane(ui).workspaceFilePath, note.path);
    assert.equal(pane(ui).workspaceContent, "local draft");
    assert.equal(pane(ui).workspaceDirty, true);
    assert.equal(ui.files.length, 1);
  }
});

test("workspace target: the file must still be a unique, selectable file in its own directory", async () => {
  for (const items of [[], [childEntry("Notes.txt")], [childEntry(note.name, true)],
    [note, note], [{ ...note, name: "new.txt" }], [{ ...note, path: demoFolder + "/other.txt" }]]) {
    const ui = await openNote();
    const old = pane(ui);
    old.onWorkspaceRefresh();
    await replyListing(ui, demoFolder, items);
    noTargetSave(ui, old);
    noTargetSave(ui);
    assert.equal(pane(ui).workspaceTargetLost, true);
    assert.equal(pane(ui).workspaceContent, "local draft");
    assert.equal(pane(ui).workspaceDirty, true);
    assert.equal(ui.files.length, 1);
  }
});

test("workspace target: verify each ancestor, not look-alike directory names", async () => {
  for (const items of [[], [childEntry("docs2", true)], [childEntry("docs")], [childEntry("docs", true)]]) {
    const directory = childEntry("docs", true);
    const nested = childEntry("nested", true, directory.path);
    const file = childEntry("x.txt", false, nested.path);
    const ui = await childView([directory]);
    selectListed(pane(ui), directory.path);
    await replyListing(ui, directory.path, [nested]);
    selectListed(pane(ui), nested.path);
    await replyListing(ui, nested.path, [file]);
    selectListed(pane(ui), file.path);
    ui.files[0].reply.resolve({ content: "nested" });
    await flush();
    pane(ui).onWorkspaceContent("hold");
    pane(ui).onWorkspacePath();
    await replyListing(ui, directory.path, [nested]);
    assert.equal(pane(ui).workspaceTargetLost, false);
    pane(ui).onWorkspacePath();
    await replyListing(ui, demoFolder, items);
    const missing = items[0]?.name !== "docs" || !items[0].isDirectory;
    assert.equal(pane(ui).workspaceTargetLost, missing);
    if (missing) noTargetSave(ui);
    else {
      pane(ui).onWorkspaceSave();
      assert.equal((ui.files[1].body as { path: string }).path, file.path);
      ui.files[1].reply.resolve({ saved: true });
      await flush();
    }
  }
});

test("workspace target: matching rows cannot silently restore an old binding, even via a stale editor callback", async () => {
  const ui = await openNote();
  const captured = pane(ui);
  captured.onWorkspaceRefresh();
  await replyListing(ui, demoFolder, []);
  const locked = pane(ui);
  locked.onWorkspaceRefresh();
  await replyListing(ui, demoFolder, [note]);
  captured.onWorkspaceContent("continued edits");
  assert.equal(pane(ui).workspaceContent, "continued edits");
  assert.equal(pane(ui).workspaceTargetLost, true);
  for (const view of [captured, locked, pane(ui)]) noTargetSave(ui, view);

  // Cancel, fail and then explicitly succeed at opening the matching row.
  selectListed(pane(ui), note.path);
  assert.equal(ui.confirmations.length, 1);
  assert.equal(ui.files.length, 1);
  ui.allowDiscard(true);
  selectListed(pane(ui), note.path);
  ui.files[1].reply.reject(new Error("synthetic"));
  await flush();
  assert.equal(pane(ui).workspaceTargetLost, true);
  assert.equal(pane(ui).workspaceContent, "continued edits");
  noTargetSave(ui);
  selectListed(pane(ui), note.path);
  ui.files[2].reply.resolve({ content: "fresh" });
  await flush();
  assert.equal(pane(ui).workspaceTargetLost, false);
  assert.equal(pane(ui).workspaceDirty, false);
  captured.onWorkspaceContent("obsolete");
  assert.equal(pane(ui).workspaceContent, "fresh");
  pane(ui).onWorkspaceContent("manual revision");
  noTargetSave(ui, captured);
  noTargetSave(ui, locked);
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET", "GET"]);
  pane(ui).onWorkspaceSave();
  assert.equal((ui.files[3].body as { content: string }).content, "manual revision");
  ui.files[3].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceSaveStatus, "saved");
});

test("workspace target: a denied pending read cannot reopen a stale row after it reappears", async () => {
  const ui = await openNote();
  ui.allowDiscard(true);
  selectListed(pane(ui), note.path);
  assert.equal(ui.files.length, 2);
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, demoFolder, []);
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, demoFolder, [note]);
  ui.files[1].reply.resolve({ content: "late" });
  await flush();
  assert.equal(pane(ui).workspaceContent, "local draft");
  assert.equal(pane(ui).workspaceTargetLost, true);
  assert.equal(pane(ui).workspaceDirty, true);
  noTargetSave(ui);
});

test("workspace target: a disproved pending switch keeps the still-valid original file and draft", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("original revision");
  ui.allowDiscard(true);
  selectListed(pane(ui), otherPath);
  ui.emit({ path: otherPath }, "workspace_changed");
  await replyListing(ui, demoFolder, [childEntry(syntheticPath.slice(demoFolder.length + 1))]);
  ui.files[1].reply.resolve({ content: "obsolete" });
  await flush();
  assert.equal(pane(ui).workspaceFilePath, syntheticPath);
  assert.equal(pane(ui).workspaceContent, "original revision");
  assert.match(pane(ui).workspaceFileIssue, /列表已变化/);
  assert.equal(pane(ui).workspaceTargetLost, false);
  assert.equal(pane(ui).workspaceDirty, true);
  pane(ui).onWorkspaceSave();
  assert.equal((ui.files[2].body as { path: string }).path, syntheticPath);
  ui.files[2].reply.resolve({ saved: true });
  await flush();
});

test("workspace target: a PUT already sent stays a receipt, not proof of a current target", async () => {
  for (const newer of [false, true]) {
    const ui = await openNote();
    const old = pane(ui);
    old.onWorkspaceSave();
    if (newer) pane(ui).onWorkspaceContent("newer draft");
    ui.emit({ path: note.path }, "workspace_changed");
    await replyListing(ui, demoFolder, []);
    assert.equal(pane(ui).workspaceSaveStatus, "saving");
    assert.equal(pane(ui).workspaceTargetLost, true);
    ui.files[1].reply.resolve({ saved: true });
    await flush();
    assert.equal(pane(ui).workspaceDirty, true);
    assert.equal(pane(ui).workspaceSaveStatus, "receipt_only");
    assert.equal(pane(ui).workspaceContent, newer ? "newer draft" : "local draft");
    noTargetSave(ui, old);
    noTargetSave(ui);
    assert.deepEqual(ui.files.map(file => file.method), ["GET", "PUT"]);
  }
});

test("workspace target: a missing write receipt cannot bypass the target lock through retry confirmation", async () => {
  for (const receiptFirst of [false, true]) {
    const ui = await openNote();
    pane(ui).onWorkspaceSave();
    if (receiptFirst) { ui.files[1].reply.resolve({}); await flush(); }
    pane(ui).onWorkspaceRefresh();
    await replyListing(ui, demoFolder, []);
    if (!receiptFirst) { ui.files[1].reply.reject(new Error("lost")); await flush(); }
    ui.allowDiscard(true);
    assert.equal(pane(ui).workspaceSaveStatus, "uncertain");
    assert.equal(pane(ui).workspaceTargetLost, true);
    noTargetSave(ui);
    assert.equal(ui.confirmations.length, 0);
    assert.equal(pane(ui).workspaceContent, "local draft");
    assert.deepEqual(ui.files.map(file => file.method), ["GET", "PUT"]);
  }
});

test("workspace target: a formerly clean file stays protected when editing starts after its removal", async () => {
  const ui = await openNote();
  pane(ui).onWorkspaceSave();
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceDirty, false);
  pane(ui).onWorkspaceRefresh();
  await replyListing(ui, demoFolder, []);
  assert.equal(pane(ui).workspaceTargetLost, true);
  assert.equal(pane(ui).workspaceSaveStatus, "receipt_only");
  pane(ui).onWorkspaceContent("later edit");
  noTargetSave(ui);
  assert.equal(pane(ui).workspaceContent, "later edit");
  assert.equal(pane(ui).workspaceDirty, true);
  assert.equal(ui.files.length, 2);
});

test("workspace target: stale, failed, malformed or unrelated listings are not proof of a changed target", async () => {
  const ui = await openNote();
  const old = pane(ui);
  old.onWorkspaceRefresh();
  old.onWorkspaceRefresh();
  await replyListing(ui, demoFolder, [note]);
  ui.listings[1].resolve({ path: demoFolder, items: [] });
  await flush();
  for (const payload of [new Error("offline"), null, { path: "/workspace/other", items: [] }, { path: demoFolder, items: "invalid" }]) {
    pane(ui).onWorkspaceRefresh();
    const ticket = ui.listings.at(-1)!;
    if (payload instanceof Error) ticket.reject(payload);
    else ticket.resolve(payload);
    await flush();
    assert.notEqual(pane(ui).workspaceTargetLost, true);
  }
  pane(ui).onWorkspaceRefresh();
  const unrelated = childEntry("notes.txt-backup", true);
  await replyListing(ui, demoFolder, [note, unrelated]);
  selectListed(pane(ui), unrelated.path);
  await replyListing(ui, unrelated.path, []);
  assert.notEqual(pane(ui).workspaceTargetLost, true);
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 0);
  assert.equal((ui.files[1].body as { path: string }).path, note.path);
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceDirty, false);
});

test("workspace target: a matching update during our own save is not evidence of another writer", async () => {
  const ui = await openNote();
  pane(ui).onWorkspaceSave();
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, demoFolder, [{ ...note, size: 42 }]);
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.notEqual(pane(ui).workspaceTargetLost, true);
  assert.equal(pane(ui).workspaceSaveStatus, "saved");
  assert.equal(pane(ui).workspaceDirty, false);
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "PUT"]);
});

async function returnToProjects(ui: ReturnType<typeof fixture>, roots = [demoRoot, otherRoot]) {
  pane(ui).onWorkspacePath();
  await replyListing(ui, "/workspace", roots);
}
async function browseOther(ui: ReturnType<typeof fixture>, items: unknown[] = []) {
  await returnToProjects(ui);
  selectListed(pane(ui), otherRoot.path);
  await replyListing(ui, otherRoot.path, items);
}

test("workspace switch: cancelling a cross-project save leaves the original draft untouched", async () => {
  const ui = await openNote();
  await browseOther(ui);
  const current = pane(ui);
  const before = ui.calls.length;
  assert.equal(current.workspacePath, otherRoot.path);
  assert.equal(current.workspaceFilePath, note.path);
  current.onWorkspaceSave();
  assert.equal(ui.calls.length, before);
  assert.equal(ui.confirmations.length, 1);
  assert.match(ui.confirmations[0], /浏览.*「other」.*原项目「demo」.*覆盖/);
  assert.doesNotMatch(ui.confirmations[0], /workspace|notes\.txt|local draft/);
  assert.equal(pane(ui).workspaceContent, "local draft");
  assert.equal(pane(ui).workspaceDirty, true);
  assert.equal(pane(ui).workspaceSaveStatus, "idle");
  assert.equal(pane(ui).workspaceTargetLost, false);
});

test("workspace switch: one confirmation permits only one PUT to the original file, never the browsed project", async () => {
  const ui = await openNote();
  await browseOther(ui, [childEntry(note.name, false, otherRoot.path)]);
  assert.equal(ui.files.length, 1);
  ui.allowDiscard(true);
  const current = pane(ui);
  current.onWorkspaceSave();
  current.onWorkspaceSave();
  assert.equal(ui.confirmations.length, 1);
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "PUT"]);
  assert.equal(JSON.stringify(ui.files[1].body), JSON.stringify({ path: note.path, content: "local draft", append: false }));
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceDirty, false);
  assert.equal(pane(ui).workspacePath, otherRoot.path);
  assert.equal(pane(ui).workspaceFilePath, note.path);
  pane(ui).onWorkspaceContent("new revision");
  ui.allowDiscard(false);
  pane(ui).onWorkspaceSave();
  assert.equal(ui.files.length, 2);
  assert.equal(ui.confirmations.length, 2);
  assert.equal(pane(ui).workspaceContent, "new revision");
});

test("workspace switch: earlier controls cannot confirm or write after moving away or returning", async () => {
  const ui = await openNote();
  const original = pane(ui);
  await browseOther(ui);
  ui.allowDiscard(true);
  noTargetSave(ui, original);
  const other = pane(ui);
  await returnToProjects(ui);
  selectListed(pane(ui), demoFolder);
  await replyListing(ui, demoFolder, [note]);
  noTargetSave(ui, original);
  noTargetSave(ui, other);
  assert.equal(ui.files.length, 1);
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 0);
  assert.equal(ui.files.length, 2);
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceSaveStatus, "saved");
});

test("workspace switch: the project list identifies the open project without an extra confirmation", async () => {
  const ui = await openNote();
  await returnToProjects(ui);
  const view = pane(ui);
  assert.equal(view.workspaceProjectContext?.source, "demo");
  assert.equal(view.workspaceProjectContext?.current, null);
  assert.equal(ui.files.length, 1);
  view.onWorkspaceSave();
  assert.equal(ui.confirmations.length, 0);
  assert.equal((ui.files[1].body as { path: string }).path, note.path);
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceDirty, false);
});

test("workspace switch: another folder in this project is not a different project", async () => {
  const ui = await openNote();
  const folder = childEntry("other", true);
  pane(ui).onWorkspaceRefresh();
  await replyListing(ui, demoFolder, [note, folder]);
  selectListed(pane(ui), folder.path);
  await replyListing(ui, folder.path, []);
  assert.ok(!pane(ui).workspaceProjectContext);
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 0);
  assert.equal((ui.files[1].body as { path: string }).path, note.path);
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceDirty, false);
});

test("workspace switch: exact checked labels distinguish prefix look-alikes even in nested folders", async () => {
  const ui = await openNote();
  const similar = rootEntry("demo副本", "/workspace/demo副本");
  await returnToProjects(ui, [demoRoot, similar]);
  const folder = childEntry("demo", true, similar.path);
  selectListed(pane(ui), similar.path);
  await replyListing(ui, similar.path, [folder]);
  selectListed(pane(ui), folder.path);
  await replyListing(ui, folder.path, []);
  const current = pane(ui);
  assert.equal(current.workspaceProjectContext?.source, "demo");
  assert.equal(current.workspaceProjectContext?.current, "demo副本");
  current.onWorkspaceSave();
  assert.equal(ui.files.length, 1);
  assert.match(ui.confirmations[0], /「demo副本」.*「demo」/);
});

test("workspace switch: one prompt covers the earlier unknown outcome and the different project", async () => {
  const ui = await openNote();
  pane(ui).onWorkspaceSave();
  ui.files[1].reply.reject(new Error("lost"));
  await flush();
  await browseOther(ui);
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 1);
  assert.match(ui.confirmations[0], /「other」.*「demo」/);
  assert.match(ui.confirmations[0], /上次保存结果待确认.*核对.*覆盖/);
  assert.equal(ui.files.length, 2);
  assert.equal(pane(ui).workspaceSaveStatus, "uncertain");
  ui.allowDiscard(true);
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 2);
  assert.equal(ui.files.length, 3);
  assert.equal((ui.files[2].body as { path: string }).path, note.path);
  ui.files[2].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceSaveStatus, "saved");
});

test("workspace switch: binding loss and size limits override a cross-project confirmation", async () => {
  const lost = await openNote();
  await returnToProjects(lost, [rootEntry("demo", "/workspace/renamed"), otherRoot]);
  selectListed(pane(lost), otherRoot.path);
  await replyListing(lost, otherRoot.path, []);
  lost.allowDiscard(true);
  assert.equal(pane(lost).workspaceTargetLost, true);
  assert.ok(!pane(lost).workspaceProjectContext);
  noTargetSave(lost);
  const large = await openNote();
  await browseOther(large);
  pane(large).onWorkspaceContent("汉".repeat(700_000));
  assert.equal(pane(large).workspaceWriteUsage.allowed, false);
  noTargetSave(large);
});

test("workspace switch: refreshed lists and failed file opens never switch the editor or auto-save", async () => {
  const ui = await openNote();
  const anotherFile = childEntry(note.name, false, otherRoot.path);
  await browseOther(ui, [anotherFile]);
  ui.emit({ path: anotherFile.path }, "workspace_changed");
  await replyListing(ui, otherRoot.path, [anotherFile]);
  ui.allowDiscard(true);
  selectListed(pane(ui), anotherFile.path);
  ui.files[1].reply.reject(new Error("failed"));
  await flush();
  const current = pane(ui);
  assert.equal(current.workspaceProjectContext?.current, "other");
  assert.equal(current.workspaceContent, "local draft");
  assert.equal(current.workspaceFilePath, note.path);
  selectListed(current, anotherFile.path);
  ui.files[2].reply.resolve({ content: "different file" });
  await flush();
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET", "GET"]);
  assert.ok(!pane(ui).workspaceProjectContext);
  assert.equal(pane(ui).workspaceFilePath, anotherFile.path);
  assert.equal(pane(ui).workspaceContent, "different file");
  noTargetSave(ui, current);
  pane(ui).onWorkspaceContent("new");
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 2); // Only the two explicit discard approvals.
  assert.equal((ui.files[3].body as { path: string }).path, anotherFile.path);
  ui.files[3].reply.resolve({ saved: true });
  await flush();
});

const pendingChoice = childEntry("other.txt");
async function pendingSwitch(dirty = true) {
  const ui = await childView([note, pendingChoice]);
  selectListed(pane(ui), note.path);
  ui.files[0].reply.resolve({ content: "original" });
  await flush();
  if (dirty) pane(ui).onWorkspaceContent("retain this unsaved text");
  ui.allowDiscard(true);
  selectListed(pane(ui), pendingChoice.path);
  assert.equal(ui.files.length, 2);
  assert.equal(ui.confirmations.length, Number(dirty));
  return ui;
}

test("workspace discard: losing the original target expires a prior decision to discard its draft", async () => {
  for (const result of [{ content: "late" }, { content: "" }, {}, new Error("late failure")]) {
    const ui = await pendingSwitch();
    ui.emit({ path: note.path }, "workspace_changed");
    await replyListing(ui, demoFolder, [pendingChoice]);
    assert.equal(pane(ui).workspaceTargetLost, true);
    const prior = pane(ui);
    if (result instanceof Error) ui.files[1].reply.reject(result);
    else ui.files[1].reply.resolve(result);
    await flush();
    const view = pane(ui);
    assert.equal(view.workspaceFilePath, note.path);
    assert.equal(view.workspaceContent, "retain this unsaved text");
    assert.equal(view.workspaceDirty, true);
    assert.equal(view.workspaceTargetLost, true);
    assert.match(view.workspaceFileIssue, /切换确认已失效/);
    assert.doesNotMatch(view.workspaceFileIssue, /retain|notes\.txt|other\.txt|读取文件失败/);
    noTargetSave(ui, prior);
    noTargetSave(ui);
    assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET"]);
    assert.equal(ui.confirmations.length, 1);
  }
});

test("workspace discard: a reappearing path or a cancelled second choice cannot revive old consent", async () => {
  const ui = await pendingSwitch();
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, demoFolder, [pendingChoice]);
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, demoFolder, [note, pendingChoice]);
  ui.files[1].reply.resolve({ content: "not approved now" });
  await flush();
  assert.equal(pane(ui).workspaceContent, "retain this unsaved text");
  ui.allowDiscard(false);
  selectListed(pane(ui), pendingChoice.path);
  assert.equal(ui.confirmations.length, 2);
  assert.equal(ui.files.length, 2);
  assert.equal(pane(ui).workspaceTargetLost, true);
  assert.equal(pane(ui).workspaceDirty, true);
});

test("workspace discard: a fresh confirmed choice after loss is allowed without an endless refresh loop", async () => {
  const ui = await pendingSwitch();
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, demoFolder, [pendingChoice]);
  assert.match(pane(ui).workspaceFileIssue, /切换确认已失效/);
  selectListed(pane(ui), pendingChoice.path);
  assert.equal(ui.confirmations.length, 2);
  assert.equal(ui.files.length, 3);
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, demoFolder, [pendingChoice]);
  ui.files[1].reply.resolve({ content: "earlier" });
  await flush();
  assert.equal(pane(ui).workspaceContent, "retain this unsaved text");
  ui.files[2].reply.resolve({ content: "confirmed replacement" });
  await flush();
  assert.equal(pane(ui).workspaceContent, "confirmed replacement");
  assert.equal(pane(ui).workspaceFilePath, pendingChoice.path);
  assert.equal(pane(ui).workspaceTargetLost, false);
  assert.equal(pane(ui).workspaceFileIssue, "");
  assert.equal(pane(ui).workspaceDirty, false);
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET", "GET"]);
});

test("workspace discard: a clean original file does not block an otherwise valid switch", async () => {
  const ui = await pendingSwitch(false);
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, demoFolder, [pendingChoice]);
  ui.files[1].reply.resolve({ content: "new file" });
  await flush();
  assert.equal(pane(ui).workspaceFilePath, pendingChoice.path);
  assert.equal(pane(ui).workspaceContent, "new file");
  assert.equal(pane(ui).workspaceTargetLost, false);
  assert.equal(ui.confirmations.length, 0);
  assert.equal(ui.files.length, 2);
});

test("workspace discard: matching, stale or failed background refreshes do not invalidate a pending decision", async () => {
  for (const kind of ["match", "stale", "failed"]) {
    const ui = await pendingSwitch();
    ui.emit({ path: note.path }, "workspace_changed");
    if (kind === "failed") {
      ui.listings[1].reject(new Error("not evidence"));
      await flush();
    } else {
      if (kind === "stale") ui.emit({ path: note.path }, "workspace_changed");
      await replyListing(ui, demoFolder, [note, pendingChoice]);
      if (kind === "stale") {
        ui.listings[1].resolve({ path: demoFolder, items: [pendingChoice] });
        await flush();
      }
    }
    ui.files[1].reply.resolve({ content: "valid" });
    await flush();
    assert.equal(pane(ui).workspaceFilePath, pendingChoice.path);
    assert.equal(pane(ui).workspaceContent, "valid");
    assert.equal(ui.confirmations.length, 1);
    assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET"]);
  }
});

test("workspace UTF-16: no isolated high or low surrogate may leave the editor, even on a direct save", async () => {
  const ui = await editor();
  const before = ui.calls.length;
  const jsonBytes = inspectWrite(syntheticPath, "").jsonUtf8Bytes + 6;
  for (let unit = 0xd800; unit <= 0xdfff; unit++) {
    const content = String.fromCharCode(unit);
    pane(ui).onWorkspaceContent(content);
    const view = pane(ui);
    view.onWorkspaceSave();
    assert.equal(ui.calls.length, before);
    assert.equal(view.workspaceContent, content);
    assert.equal(view.workspaceDirty, true);
    assert.equal(view.workspaceWriteUsage.allowed, false);
    assert.equal(view.workspaceWriteUsage.unpairedSurrogateAt, 0);
    assert.equal(view.workspaceWriteUsage.jsonUtf8Bytes, jsonBytes);
    assert.equal(view.workspaceWriteUsage.contentUtf16Units, 1);
  }
  assert.equal(ui.confirmations.length, 0);
});

test("workspace UTF-16: all Unicode scalars remain eligible with the original wire byte count", async () => {
  const ui = await editor();
  let checked = 0;
  for (let start = 0; start < 0x110000; start += 0x800) {
    if (start === 0xd800) continue;
    const content = String.fromCodePoint(...Array.from({ length: 0x800 }, (_, i) => start + i));
    pane(ui).onWorkspaceContent(content);
    const { workspaceWriteUsage: usage, workspaceContent } = pane(ui);
    assert.equal(usage.allowed, true);
    assert.equal(usage.unpairedSurrogateAt, null);
    assert.equal(usage.jsonUtf8Bytes, inspectWrite(syntheticPath, content).jsonUtf8Bytes);
    assert.equal(usage.contentUtf16Units, content.length);
    assert.equal(workspaceContent, content);
    checked += 0x800;
  }
  assert.equal(checked, 1_112_064);
  assert.equal(ui.files.length, 1);
});

test("workspace UTF-16: locate the first malformed unit without exposing or repairing the text", async () => {
  const ui = await editor();
  for (const [content, index] of [
    ["a\ud800b", 1], ["a\udfffb", 1], ["\udc00\ud800", 0], ["\ud800x\udc00", 0],
    ["\ud800🙂", 0], ["🙂\udfff", 2], ["\ufffd?\udfff🙂\ud800", 2],
    ["a".repeat(8191) + "🙂\ud800", 8193], ["a".repeat(16383) + "\udfff", 16383],
  ] as const) {
    pane(ui).onWorkspaceContent(content);
    const view = pane(ui);
    view.onWorkspaceSave();
    assert.equal(ui.files.length, 1);
    assert.equal(view.workspaceWriteUsage.unpairedSurrogateAt, index);
    assert.equal(view.workspaceWriteUsage.jsonUtf8Bytes, inspectWrite(syntheticPath, content).jsonUtf8Bytes);
    assert.equal(view.workspaceContent, content);
    assert.equal(ui.render().globalError, "");
  }
});

test("workspace UTF-16: old callbacks stay inert and only a fresh explicit save submits a repaired draft", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("old valid text");
  const stale = pane(ui);
  stale.onWorkspaceContent("A\ud83dB");
  stale.onWorkspaceSave();
  const broken = pane(ui);
  broken.onWorkspaceSave();
  assert.equal(ui.files.length, 1);
  assert.equal(pane(ui).workspaceContent, "A\ud83dB");
  const repaired = "A🙂B";
  broken.onWorkspaceContent(repaired);
  broken.onWorkspaceSave();
  stale.onWorkspaceSave();
  await flush();
  assert.equal(ui.files.length, 1);
  const current = pane(ui);
  assert.equal(current.workspaceWriteUsage.unpairedSurrogateAt, null);
  assert.equal(current.workspaceWriteUsage.allowed, true);
  assert.equal(current.workspaceDirty, true);
  current.onWorkspaceSave();
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "PUT"]);
  assert.equal(JSON.stringify(ui.files[1].body), JSON.stringify({ path: syntheticPath, content: repaired, append: false }));
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceDirty, false);
  assert.equal(pane(ui).workspaceWriteUsage, null);
});

test("workspace UTF-16: exact, oversized and unmeasurable JSON keep independent checks", async () => {
  const room = limits.httpRequestBodyBytes - inspectWrite(syntheticPath, "").jsonUtf8Bytes;
  for (const missingEncoder of [false, true]) {
    const ui = await editor(missingEncoder);
    for (const extra of [0, 1]) {
      const content = "a".repeat(room - 6 + extra) + "\udfff";
      pane(ui).onWorkspaceContent(content);
      const view = pane(ui);
      view.onWorkspaceSave();
      assert.equal(ui.files.length, 1);
      assert.equal(view.workspaceWriteUsage.allowed, false);
      assert.equal(view.workspaceWriteUsage.unpairedSurrogateAt, content.length - 1);
      assert.equal(view.workspaceWriteUsage.jsonUtf8Bytes, missingEncoder ? null : limits.httpRequestBodyBytes + extra);
      assert.equal(view.workspaceContent, content);
    }
    pane(ui).onWorkspaceContent("a".repeat(room - 4) + "🙂");
    const usage = pane(ui).workspaceWriteUsage;
    assert.equal(usage.allowed, !missingEncoder);
    assert.equal(usage.jsonUtf8Bytes, missingEncoder ? null : limits.httpRequestBodyBytes);
    assert.equal(usage.unpairedSurrogateAt, null);
    assert.equal(ui.files.length, 1);
  }
});

test("workspace UTF-16: no receipt for a previous revision can approve the new malformed draft", async () => {
  for (const saved of [true, false]) {
    const ui = await editor();
    pane(ui).onWorkspaceContent("v1");
    pane(ui).onWorkspaceSave();
    pane(ui).onWorkspaceContent("v2\ud800");
    ui.files[1].reply.resolve({ saved });
    await flush();
    const view = pane(ui);
    assert.equal(view.workspaceSaveStatus, saved ? "newer" : "uncertain");
    assert.equal(view.workspaceDirty, true);
    assert.equal(view.workspaceContent, "v2\ud800");
    view.onWorkspaceSave();
    assert.equal(ui.confirmations.length, 0);
    assert.equal(ui.files.length, 2);
    pane(ui).onWorkspaceContent("v2");
    assert.equal(ui.files.length, 2);
    pane(ui).onWorkspaceSave();
    assert.equal(ui.confirmations.length, saved ? 0 : 1);
    assert.equal(ui.files.length, saved ? 3 : 2);
    if (saved) ui.files[2].reply.resolve({ saved: true });
    await flush();
  }
});

test("workspace UTF-16: a blocked file draft does not pause an unrelated chat request", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("retained\udc00");
  assert.equal(pane(ui).workspaceWriteUsage.allowed, false);
  const send = ui.render().onSend("normal chat", []);
  ui.runs[0].resolve({ taskId: "task-1" });
  assert.equal(await send, true);
  await flush();
  assert.equal(ui.render().activeTaskId, "task-1");
  assert.equal(ui.files.length, 1);
  assert.equal(pane(ui).workspaceContent, "retained\udc00");
});

test("workspace read notice: a matching change disqualifies success, empty, invalid and failed replies", async () => {
  for (const listFirst of [true, false]) {
    for (const result of [{ content: "old" }, { content: "" }, {}, new Error("late failure")]) {
      const ui = await pendingSwitch();
      ui.emit({ path: pendingChoice.path }, "workspace_changed");
      if (listFirst) await replyListing(ui, demoFolder, [note, { ...pendingChoice, size: 3 }]);
      if (result instanceof Error) ui.files[1].reply.reject(result);
      else ui.files[1].reply.resolve(result);
      await flush();
      if (!listFirst) await replyListing(ui, demoFolder, [note, { ...pendingChoice, size: 3 }]);
      const view = pane(ui);
      assert.equal(view.workspaceFilePath, note.path);
      assert.equal(view.workspaceContent, "retain this unsaved text");
      assert.equal(view.workspaceDirty, true);
      assert.equal(view.workspaceTargetLost, false);
      assert.match(view.workspaceFileIssue, /读取.*变更通知.*未打开.*重新选择/);
      assert.doesNotMatch(view.workspaceFileIssue, /retain|old|notes\.txt|other\.txt|失败|已删除|他人/);
      assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET"]);
      assert.equal(ui.confirmations.length, 1);
    }
  }
});

test("workspace read notice: the first open can be retried manually even after duplicate notices", async () => {
  const ui = await childView([note]);
  selectListed(pane(ui), note.path);
  for (let i = 0; i < 2; i++) {
    ui.emit({ path: note.path }, "workspace_changed");
    await replyListing(ui, demoFolder, [note]);
  }
  ui.files[0].reply.resolve({ content: "old" });
  await flush();
  assert.equal(pane(ui).workspaceFilePath, null);
  assert.equal(pane(ui).workspaceContent, "");
  assert.match(pane(ui).workspaceFileIssue, /重新选择/);
  assert.equal(ui.files.length, 1);
  selectListed(pane(ui), note.path);
  ui.files[1].reply.resolve({ content: "manual reopen" });
  await flush();
  assert.equal(pane(ui).workspaceContent, "manual reopen");
  assert.equal(pane(ui).workspaceFileIssue, "");
  assert.equal(ui.confirmations.length, 0);
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET"]);
});

test("workspace read notice: the previous request cannot invalidate a fresh same-path choice", async () => {
  for (const firstSettlesFirst of [false, true]) {
    const ui = await pendingSwitch();
    ui.emit({ path: pendingChoice.path }, "workspace_changed");
    await replyListing(ui, demoFolder, [note, pendingChoice]);
    assert.match(pane(ui).workspaceFileIssue, /变更通知/);
    ui.allowDiscard(false);
    selectListed(pane(ui), pendingChoice.path);
    assert.equal(ui.files.length, 2);
    assert.equal(pane(ui).workspaceContent, "retain this unsaved text");
    ui.allowDiscard(true);
    selectListed(pane(ui), pendingChoice.path);
    assert.equal(ui.files.length, 3);
    if (firstSettlesFirst) ui.files[1].reply.resolve({ content: "late old reply" });
    await flush();
    assert.equal(pane(ui).workspaceContent, "retain this unsaved text");
    ui.files[2].reply.resolve({ content: "new response" });
    await flush();
    if (!firstSettlesFirst) ui.files[1].reply.reject(new Error("late old failure"));
    await flush();
    assert.equal(pane(ui).workspaceContent, "new response");
    assert.equal(pane(ui).workspaceFilePath, pendingChoice.path);
    assert.equal(pane(ui).workspaceDirty, false);
    assert.equal(pane(ui).workspaceFileIssue, "");
    assert.equal(ui.confirmations.length, 3);
    assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET", "GET"]);
  }
});

test("workspace read notice: no normalization, guessing or prefix match can cancel an unrelated GET", async () => {
  const ui = await pendingSwitch();
  for (const data of [
    null, {}, { path: null }, { path: [pendingChoice.path] }, { path: 1 },
    { path: note.path }, { path: demoFolder }, { path: pendingChoice.path + "-backup" },
    { path: pendingChoice.path + "/" }, { path: pendingChoice.path + " " },
    { path: pendingChoice.path.toUpperCase() }, { path: encodeURIComponent(pendingChoice.path) },
  ]) {
    ui.emit(data, "workspace_changed");
    await replyListing(ui, demoFolder, [note, pendingChoice]);
    assert.equal(pane(ui).workspaceFileIssue, "");
  }
  ui.files[1].reply.resolve({ content: "chosen" });
  await flush();
  assert.equal(pane(ui).workspaceFilePath, pendingChoice.path);
  assert.equal(pane(ui).workspaceContent, "chosen");
  assert.equal(ui.confirmations.length, 1);
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET"]);
});

test("workspace read notice: an event for the superseded choice cannot cancel the current read", async () => {
  const ui = await editor();
  selectFile(ui, otherPath);
  const slow = childEntry("slow");
  selectFile(ui, slow.path);
  ui.emit({ path: otherPath }, "workspace_changed");
  await replyListing(ui, demoFolder, [
    childEntry(syntheticPath.slice(demoFolder.length + 1)), childEntry("second.txt"), slow,
  ]);
  ui.files[1].reply.resolve({ content: "discarded" });
  await flush();
  ui.files[2].reply.resolve({ content: "current" });
  await flush();
  assert.equal(pane(ui).workspaceFilePath, slow.path);
  assert.equal(pane(ui).workspaceContent, "current");
  assert.equal(pane(ui).workspaceFileIssue, "");
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET", "GET"]);
});

test("workspace read notice: a failed or malformed listing cannot re-enable the earlier snapshot", async () => {
  for (const fail of [true, false]) {
    const ui = await pendingSwitch(false);
    ui.emit({ path: pendingChoice.path }, "workspace_changed");
    if (fail) ui.listings.at(-1)!.reject(new Error("list failed"));
    else ui.listings.at(-1)!.resolve({ path: demoFolder, items: null });
    await flush();
    ui.files[1].reply.resolve({ content: "obsolete" });
    await flush();
    assert.equal(pane(ui).workspaceFilePath, note.path);
    assert.equal(pane(ui).workspaceContent, "original");
    assert.equal(pane(ui).workspaceDirty, false);
    assert.equal(pane(ui).workspaceTargetLost, false);
    assert.match(pane(ui).workspaceFileIssue, /变更通知/);
    assert.notEqual(pane(ui).workspaceListIssue, "");
    assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET"]);
  }
});

test("workspace read notice: same-file reopening also keeps the draft when the snapshot is in doubt", async () => {
  const ui = await openNote();
  ui.allowDiscard(true);
  selectListed(pane(ui), note.path);
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, demoFolder, [note]);
  ui.files[1].reply.resolve({ content: "possibly stale" });
  await flush();
  assert.equal(pane(ui).workspaceContent, "local draft");
  assert.equal(pane(ui).workspaceDirty, true);
  assert.match(pane(ui).workspaceFileIssue, /变更通知/);
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET"]);
});

function assertNeutralOverwrite(message: string) {
  assert.match(message, /同一路径.*变更通知.*可能来自本页.*版本.*核对.*覆盖/);
  assert.doesNotMatch(message, /他人|其他人|已冲突|已删除|版本一致|notes\.txt|workspace|local draft|private/);
}
async function noteNotice(ui: ReturnType<typeof fixture>) {
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, demoFolder, [{ ...note, size: 7 }]);
}

test("workspace overwrite notice: before or after a same-size refresh, no silent first PUT", async () => {
  for (const afterList of [false, true]) {
    const ui = await openNote();
    const captured = pane(ui);
    ui.emit({ path: note.path }, "workspace_changed");
    if (afterList) await replyListing(ui, demoFolder, [{ ...note, size: 7 }]);
    (afterList ? pane(ui) : captured).onWorkspaceSave();
    if (!afterList) await replyListing(ui, demoFolder, [{ ...note, size: 7 }]);
    assert.equal(ui.files.length, 1);
    assert.equal(ui.confirmations.length, 1);
    assertNeutralOverwrite(ui.confirmations[0]);
    assert.equal(pane(ui).workspaceContent, "local draft");
    assert.equal(pane(ui).workspaceDirty, true);
    assert.equal(pane(ui).workspaceSaveStatus, "idle");
    ui.allowDiscard(true);
    const current = pane(ui);
    current.onWorkspaceSave();
    current.onWorkspaceSave();
    assert.equal(ui.confirmations.length, 2);
    assertNeutralOverwrite(ui.confirmations[1]);
    assert.deepEqual(ui.files.map(file => file.method), ["GET", "PUT"]);
    assert.equal(JSON.stringify(ui.files[1].body), JSON.stringify({ path: note.path, content: "local draft", append: false }));
    ui.files[1].reply.resolve({ saved: true });
    await flush();
    pane(ui).onWorkspaceContent("later");
    pane(ui).onWorkspaceSave();
    assert.equal(ui.confirmations.length, 2);
    assert.equal(ui.files.length, 3);
    ui.files[2].reply.resolve({ saved: true });
    await flush();
  }
});

test("workspace overwrite notice: a second identical event after the answer revokes that answer", async () => {
  const ui = await openNote();
  await noteNotice(ui);
  ui.allowDiscard(true);
  ui.afterNextAnswer(() => ui.emit({ path: note.path }, "workspace_changed"));
  pane(ui).onWorkspaceSave();
  assert.equal(ui.files.length, 1);
  assert.equal(ui.confirmations.length, 1);
  assert.match(pane(ui).workspaceFileIssue, /确认.*新.*变更通知.*未发送.*核对/);
  assert.equal(pane(ui).workspaceSaveStatus, "idle");
  await replyListing(ui, demoFolder, [note]);
  assert.equal(pane(ui).workspaceContent, "local draft");
  assert.equal(pane(ui).workspaceDirty, true);
  ui.allowDiscard(false);
  pane(ui).onWorkspaceSave();
  assertNeutralOverwrite(ui.confirmations[1]);
  assert.equal(ui.files.length, 1);
  ui.allowDiscard(true);
  pane(ui).onWorkspaceSave();
  assertNeutralOverwrite(ui.confirmations[2]);
  assert.equal(ui.files.length, 2);
  assert.equal(pane(ui).workspaceFileIssue, "");
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceDirty, false);
});

test("workspace overwrite notice: even a first event after cross-project consent cancels that send", async () => {
  const ui = await openNote();
  await browseOther(ui);
  ui.allowDiscard(true);
  ui.afterNextAnswer(() => ui.emit({ path: note.path }, "workspace_changed"));
  pane(ui).onWorkspaceSave();
  assert.equal(ui.files.length, 1);
  assert.equal(ui.confirmations.length, 1);
  assert.doesNotMatch(ui.confirmations[0], /变更通知/);
  assert.match(pane(ui).workspaceFileIssue, /未发送/);
  await replyListing(ui, otherRoot.path, []);
  ui.allowDiscard(false);
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 2);
  assert.match(ui.confirmations[1], /other.*demo/);
  assertNeutralOverwrite(ui.confirmations[1]);
  assert.equal(ui.files.length, 1);
});

test("workspace overwrite notice: a draft edited after consent is not the confirmed revision", async () => {
  const ui = await openNote();
  await noteNotice(ui);
  ui.allowDiscard(true);
  ui.afterNextAnswer(() => pane(ui).onWorkspaceContent("newer draft"));
  pane(ui).onWorkspaceSave();
  assert.equal(ui.files.length, 1);
  assert.equal(pane(ui).workspaceContent, "newer draft");
  assert.equal(pane(ui).workspaceDirty, true);
  ui.allowDiscard(false);
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 2);
  assertNeutralOverwrite(ui.confirmations[1]);
  assert.equal(ui.files.length, 1);
});

test("workspace overwrite notice: a possible own echo during or after a PUT is only for a later decision", async () => {
  for (const when of ["during", "after", "during-with-newer-edit"]) {
    const ui = await openNote();
    pane(ui).onWorkspaceSave();
    if (when === "during-with-newer-edit") pane(ui).onWorkspaceContent("newer");
    if (when !== "after") {
      await noteNotice(ui);
      assert.equal(pane(ui).workspaceSaveStatus, "saving");
      assert.equal(ui.confirmations.length, 0);
    }
    ui.files[1].reply.resolve({ saved: true });
    await flush();
    if (when === "after") await noteNotice(ui);
    const newer = when === "during-with-newer-edit";
    assert.equal(pane(ui).workspaceSaveStatus, newer ? "newer" : "saved");
    assert.equal(pane(ui).workspaceDirty, newer);
    assert.equal(pane(ui).workspaceTargetLost, false);
    assert.equal(ui.confirmations.length, 0);
    assert.deepEqual(ui.files.map(file => file.method), ["GET", "PUT"]);
    if (!newer) pane(ui).onWorkspaceContent("newer");
    pane(ui).onWorkspaceSave();
    assert.equal(ui.confirmations.length, 1);
    assertNeutralOverwrite(ui.confirmations[0]);
    assert.equal(ui.files.length, 2);
    assert.equal(pane(ui).workspaceContent, "newer");
    assert.equal(pane(ui).workspaceDirty, true);
  }
});

test("workspace overwrite notice: uncertainty, browsing elsewhere and the path notice use one decision", async () => {
  const ui = await openNote();
  pane(ui).onWorkspaceSave();
  ui.files[1].reply.reject(new Error("response missing"));
  await flush();
  await browseOther(ui);
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, otherRoot.path, []);
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 1);
  assertNeutralOverwrite(ui.confirmations[0]);
  assert.match(ui.confirmations[0], /other.*demo/);
  assert.match(ui.confirmations[0], /上次保存结果待确认/);
  assert.equal(pane(ui).workspaceSaveStatus, "uncertain");
  assert.equal(ui.files.length, 2);
  ui.allowDiscard(true);
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 2);
  assert.equal((ui.files[2].body as { path: string }).path, note.path);
  ui.files[2].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceSaveStatus, "saved");
});

test("workspace overwrite notice: a clean open retains the notice through edits and failed listings", async () => {
  const ui = await editor();
  ui.emit({ path: syntheticPath }, "workspace_changed");
  ui.listings.at(-1)!.reject(new Error("listing unavailable"));
  await flush();
  assert.equal(pane(ui).workspaceDirty, false);
  assert.equal(ui.confirmations.length, 0);
  pane(ui).onWorkspaceContent("private draft");
  pane(ui).onWorkspaceSave();
  assert.equal(ui.files.length, 1);
  assert.equal(ui.confirmations.length, 1);
  assertNeutralOverwrite(ui.confirmations[0]);
  assert.equal(pane(ui).workspaceContent, "private draft");
});

test("workspace overwrite notice: a failed reopen keeps it, a successful new opening does not inherit it", async () => {
  const ui = await openNote();
  await noteNotice(ui);
  const old = pane(ui);
  ui.allowDiscard(true);
  selectListed(old, note.path);
  ui.files[1].reply.reject(new Error("old opening remains"));
  await flush();
  ui.allowDiscard(false);
  pane(ui).onWorkspaceSave();
  assert.equal(ui.files.length, 2);
  assertNeutralOverwrite(ui.confirmations[1]);
  ui.allowDiscard(true);
  selectListed(pane(ui), note.path);
  ui.files[2].reply.resolve({ content: "manually reopened" });
  await flush();
  old.onWorkspaceSave();
  pane(ui).onWorkspaceContent("fresh draft");
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 3);
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET", "GET", "PUT"]);
  assert.equal((ui.files[3].body as { content: string }).content, "fresh draft");
  ui.files[3].reply.resolve({ saved: true });
  await flush();
});

test("workspace overwrite notice: encoding, capacity and target loss still take precedence", async () => {
  const ui = await openNote();
  await noteNotice(ui);
  for (const text of ["private\ud800", "x".repeat(limits.httpRequestBodyBytes)]) {
    pane(ui).onWorkspaceContent(text);
    pane(ui).onWorkspaceSave();
    assert.equal(ui.confirmations.length, 0);
    assert.equal(ui.files.length, 1);
  }
  pane(ui).onWorkspaceContent("valid");
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 1);
  assertNeutralOverwrite(ui.confirmations[0]);
  ui.emit({ path: note.path }, "workspace_changed");
  await replyListing(ui, demoFolder, []);
  ui.allowDiscard(true);
  pane(ui).onWorkspaceSave();
  assert.equal(pane(ui).workspaceTargetLost, true);
  assert.equal(ui.confirmations.length, 1);
  assert.equal(ui.files.length, 1);
});

test("workspace overwrite notice: unrelated paths or malformed payloads never demand an overwrite decision", async () => {
  const ui = await openNote();
  for (const data of [null, {}, { path: [note.path] }, { path: 5 }, { path: note.path + " " },
    { path: note.path + ".bak" }, { path: demoFolder }, { path: note.path.toUpperCase() },
    { path: encodeURIComponent(note.path) }, { path: otherRoot.path + "/" + note.name }]) {
    ui.emit(data, "workspace_changed");
    await replyListing(ui, demoFolder, [note]);
  }
  pane(ui).onWorkspaceSave();
  assert.equal(ui.confirmations.length, 0);
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "PUT"]);
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.equal(pane(ui).workspaceSaveStatus, "saved");
});

// Only App callbacks, synthetic elements and explicit render passes, not a browser focus test.
// node --experimental-strip-types --test --test-name-pattern='^conversation drawer:' tests/task{Entry,Panel}.test.ts
async function drawerFixture(source = "ChatPanel") {
  const ui = fixture();
  await ui.login();
  const media = new EventTarget() as EventTarget & { matches: boolean };
  media.matches = true;
  const page = { body: {}, activeElement: null as any, hidden: false, hasFocus: () => true,
    defaultView: { matchMedia: (query: string) => { assert.equal(query, "(max-width: 1100px)"); return media; } } };
  function node() {
    return { ownerDocument: page, isConnected: true, disabled: false, getClientRects: () => [{}],
      focus() { page.activeElement = this; }, contains(target: unknown) { return target === this; } };
  }
  const opener = node(), scrim = node(), outside = node(), search = { ...node(), type: "search", value: "demo" };
  const panel = { ...node(), contains: (target: unknown): boolean => target === panel || target === search };
  const sidebar = () => ui.render("ConversationSidebar");
  const mask = () => { const button = ui.render("button"); assert.equal(button.className, "conversation-scrim"); return button; };
  if (sidebar().panelRef) sidebar().panelRef.current = panel;
  if (mask().ref) mask().ref.current = scrim;
  const open = () => {
    opener.focus();
    ui.render(source).onOpenConversations({ currentTarget: opener });
    return sidebar();
  };
  const shown = () => ui.render("div").className.includes("conversations-open");
  function escape(handler: any, currentTarget: any, props: object = {}) {
    const calls: string[] = [];
    handler?.({ key: "Escape", currentTarget, target: page.activeElement, nativeEvent: {},
      preventDefault() { calls.push("prevent"); }, stopPropagation() { calls.push("stop"); }, ...props });
    return calls;
  }
  return { ui, page, media, opener, panel, search, outside, scrim, sidebar, mask, open, shown, escape };
}

for (const source of ["ChatPanel", "ContextPane"]) {
  test("conversation drawer: the backdrop returns focus to its actual " + source + " opener", async () => {
    const d = await drawerFixture(source);
    const before = d.ui.calls.length;
    d.open();
    assert.equal(d.shown(), true);
    d.scrim.focus();
    d.mask().onClick();
    assert.equal(d.shown(), false);
    assert.equal(d.page.activeElement, d.opener);
    assert.equal(d.ui.calls.length, before);
  });
}

test("conversation drawer: focus enters the panel, Escape dismisses once without any request", async () => {
  const d = await drawerFixture();
  const before = d.ui.calls.length;
  const side = d.open();
  assert.equal(d.page.activeElement, d.panel);
  assert.deepEqual(d.escape(side.onDrawerKeyDown, d.panel), ["prevent", "stop"]);
  assert.equal(d.shown(), false);
  assert.equal(d.page.activeElement, d.opener);
  assert.equal(d.sidebar().onDrawerKeyDown, undefined);
  assert.equal(d.ui.calls.length, before);
});

test("conversation drawer: native search, composition, repeats, handled keys and foreign focus keep their layer", async () => {
  const d = await drawerFixture();
  const handler = d.open().onDrawerKeyDown;
  d.search.focus();
  assert.deepEqual(d.escape(handler, d.panel), ["stop"]); // retain native search handling; no outer dismissal
  d.search.value = "";
  for (const props of [{ repeat: true }, { key: "Enter" }, { defaultPrevented: true }, { ctrlKey: true },
    { metaKey: true }, { shiftKey: true }, { altKey: true }, { nativeEvent: { isComposing: true } },
    { nativeEvent: { keyCode: 229 } }, { target: d.panel }]) {
    assert.deepEqual(d.escape(handler, d.panel, props), []);
  }
  d.outside.focus();
  assert.deepEqual(d.escape(handler, d.panel), []);
  assert.equal(d.shown(), true);
  d.search.focus();
  assert.deepEqual(d.escape(handler, d.panel), ["prevent", "stop"]);
  assert.equal(d.shown(), false);
  assert.equal(d.page.activeElement, d.opener);
});

test("conversation drawer: create and select keep their original actions and restore the opener", async () => {
  const d = await drawerFixture("ContextPane");
  const before = d.ui.calls.length;
  const first = d.open();
  d.panel.focus();
  first.onCreate({ mode: "normal" });
  assert.equal(d.shown(), false);
  assert.equal(d.page.activeElement, d.opener);
  assert.equal(d.ui.calls.length, before);
  const next = d.open();
  d.panel.focus();
  next.onSelect({ id: "B" });
  assert.equal(d.shown(), false);
  assert.equal(d.page.activeElement, d.opener);
  assert.deepEqual(d.ui.calls.slice(before), ["/conversations/B/messages", "/conversations/B/approvals"]);
});

test("conversation drawer: a stale close cannot affect a later visit; resizing drops the overlay without refocusing", async () => {
  const d = await drawerFixture();
  const old = d.open();
  const staleClick = d.mask().onClick;
  staleClick();
  assert.equal(d.shown(), false);
  d.open();
  staleClick();
  assert.deepEqual(d.escape(old.onDrawerKeyDown, d.panel), []);
  assert.equal(d.shown(), true);
  d.media.matches = false;
  d.media.dispatchEvent(new Event("change"));
  assert.equal(d.shown(), false);
  assert.notEqual(d.page.activeElement, d.opener);
});

test("conversation drawer: Escape on the mask works, but detached triggers and moved focus are never reclaimed", async () => {
  const d = await drawerFixture();
  d.open();
  d.scrim.focus();
  d.opener.isConnected = false;
  assert.deepEqual(d.escape(d.mask().onKeyDown, d.scrim), ["prevent", "stop"]);
  assert.equal(d.shown(), false);
  assert.notEqual(d.page.activeElement, d.opener);
  d.opener.isConnected = true;
  d.open();
  d.mask().onClick();
  d.outside.focus();
  assert.equal(d.shown(), false);
  assert.equal(d.page.activeElement, d.outside);
});
