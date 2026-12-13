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
  const listeners = new Map<string, (e: { data: string }) => void>();
  const runs: Array<ReturnType<typeof Promise.withResolvers<any>>> = [];
  const conversations = [{ id: "A" }, { id: "B" }];
  const calls: string[] = [];
  let approvals = Promise.resolve<unknown[]>([]);
  let decisions = Promise.resolve<unknown>({ accepted: true });
  const api = {
    setAuthToken() {},
    eventsUrl: () => "synthetic",
    async request(path: string) {
      calls.push(path);
      if (path === "/session/bootstrap" || path === "/bootstrap") return {};
      if (path === "/conversations") return conversations;
      if (path.endsWith("/messages")) return [];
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
    render, runs, calls,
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
