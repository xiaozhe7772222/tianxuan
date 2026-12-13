// Render the actual ChatPanel with React DOM's server renderer. No browser,
// network, credentials or Android services are involved.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { runInNewContext } from "node:vm";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ts from "typescript";

const nodeRequire = createRequire(import.meta.url);
const modules = new Map<string, any>();
function load(name: string): any {
  if (name === "react" || name === "react/jsx-runtime") return nodeRequire(name);
  if (modules.has(name)) return modules.get(name);
  const fileName = name.startsWith("../") ? name.slice(3) + ".ts" : "components/" + name.slice(2) + ".tsx";
  const file = name === "./api" ? "api.ts" : fileName;
  const code = readFileSync(new URL("../src/" + file, import.meta.url), "utf8");
  const js = ts.transpileModule(code, { fileName: file, compilerOptions: {
    target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX,
  } }).outputText;
  const exports = {};
  runInNewContext(js, { exports, require: load });
  modules.set(name, exports);
  return exports;
}
const { ChatPanel } = load("./ChatPanel");

function render(extra: object) {
  return renderToStaticMarkup(createElement(ChatPanel, {
    conversation: { id: "A" },
    messages: [{ id: "m", user: 1, content: { text: "example" } }],
    approvals: [{ id: "card", riskLevel: "low", summary: "example" }],
    sending: false, activeTaskId: null, quickPhrases: [], offline: false,
    awaitingApproval: false, unresolvedSince: null, ...extra,
  }));
}

test("panel: unknown state is visibly distinct from run failure, completion and connection health", () => {
  const markup = render({ unresolvedSince: 1000 });
  assert.match(markup, /role="status"/);
  assert.match(markup, /1970-01-01T00:00:01\.000Z/);
  assert.match(markup, /状态待确认/);
  assert.doesNotMatch(markup, /已完成|失败|等待审批|aria-label="停止"/);
  assert.match(markup, /aria-label="发送" disabled/);
  assert.match(markup, /disabled="">拒绝/);
  assert.match(markup, /disabled="">批准并继续/);
  assert.doesNotMatch(markup, /<textarea[^>]*disabled/);
});

test("panel: disconnected, confirmed waiting and normal running have distinct controls", () => {
  const offline = render({ offline: true });
  assert.match(offline, /实时连接中断/);
  assert.match(offline, /disabled="">批准并继续/);
  const waiting = render({ awaitingApproval: true });
  assert.match(waiting, /任务正在等待审批/);
  assert.doesNotMatch(waiting, /状态待确认|disabled="">批准并继续/);
  assert.match(waiting, /aria-label="发送" disabled/);
  const running = render({ activeTaskId: "turn" });
  assert.match(running, /aria-label="停止"/);
  assert.doesNotMatch(running, /状态待确认|任务正在等待审批/);
});

test("panel: retained loading messages cannot suggest live progress while unconfirmed", () => {
  const markup = render({ unresolvedSince: 1000, messages: [
    { id: "a", type: 2, isLoading: true, content: { status: "running", toolTitle: "example" } },
    { id: "b", type: 1, isLoading: true, content: {}, reasoningContent: "note" },
  ] });
  assert.match(markup, /tool-message status-unknown/);
  assert.match(markup, /思考过程/);
  assert.doesNotMatch(markup, /thinking-dots|shimmer|正在思考|status-running/);
});

test("panel: stop receipt wording distinguishes requested, missing and unconfirmed without claiming completion", () => {
  for (const [unresolvedReason, message] of [
    ["cancel_requested", "宿主已收到停止请求"],
    ["cancel_missing", "宿主未找到对应的任务记录"],
    ["cancel_uncertain", "停止请求的结果待确认"],
  ]) {
    const markup = render({ unresolvedReason, unresolvedSince: 1000 });
    assert.ok(markup.includes(message));
    assert.match(markup, /role="status"/);
    assert.match(markup, /1970-01-01T00:00:01\.000Z/);
    assert.doesNotMatch(markup, /连接曾中断|已停止|已完成|已取消|已失败|aria-label="停止"/);
    assert.match(markup, /aria-label="发送" disabled/);
    assert.match(markup, /disabled="">批准并继续/);
    assert.doesNotMatch(markup, /<textarea[^>]*disabled/);
  }
});


test("panel: uncertain submission keeps the draft editable without inviting a repeat", () => {
  const markup = render({ unresolvedReason: "send_uncertain", unresolvedSince: 1000 });
  assert.match(markup, /发送结果待确认/);
  assert.match(markup, /请勿重复提交/);
  assert.doesNotMatch(markup, /连接曾中断|发送失败|已完成|aria-label="停止"/);
  assert.match(markup, /aria-label="发送" disabled/);
  assert.match(markup, /disabled="">批准并继续/);
  assert.doesNotMatch(markup, /<textarea[^>]*disabled/);
});
