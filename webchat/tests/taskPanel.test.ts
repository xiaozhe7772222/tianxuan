// Render the actual ChatPanel with React DOM's server renderer. No browser,
// network, credentials or Android services are involved.
import assert from "node:assert/strict";
import { getEventListeners } from "node:events";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { runInNewContext } from "node:vm";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ts from "typescript";
import { limits } from "./contracts/workspaceBoundary.ts";
import { syntheticUtf8File } from "./contracts/workspaceUtf8.ts";
import { workspacePreviewController, type WorkspacePreviewEntry } from "../src/workspacePreview.ts";
import { previewSurfaceEvents } from "./support/previewHost.ts";
import { readonlyPreview } from "./support/workspacePreviewController.ts";
import type { PreviewEntry } from "./contracts/workspacePreview.ts";

const nodeRequire = createRequire(import.meta.url);
const modules = new Map<string, any>();
function load(name: string): any {
  if (name === "react" || name === "react/jsx-runtime") return nodeRequire(name);
  if (name === "./SafeWorkspacePreview.css") return {}; // CSS rules are checked separately.
  if (modules.has(name)) return modules.get(name);
  const fileName = name.startsWith("../") ? name.slice(3) + ".ts" : "components/" + name.slice(2) + ".tsx";
  const file = name === "./api" ? "api.ts" : fileName;
  const code = readFileSync(new URL("../src/" + file, import.meta.url), "utf8");
  const js = ts.transpileModule(code, { fileName: file, compilerOptions: {
    target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX,
  } }).outputText;
  const exports = {};
  runInNewContext(js, { exports, require: load, AbortController });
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

function verificationHelp(markup: string): string {
  const guide = markup.match(/<details class="task-check-guide">[\s\S]*?<\/details>/g);
  assert.equal(guide?.length, 1, "expected one initially closed, read-only verification guide");
  return guide![0];
}

test("verification: all unresolved reasons offer native instructions, not an action or a host lookup", () => {
  for (const unresolvedReason of [undefined, "cancel_requested", "cancel_uncertain", "cancel_missing", "send_uncertain"]) {
    const markup = render({
      unresolvedReason, unresolvedSince: 1735689600000,
      conversation: { id: "internal-session", title: "核对一号", workspace: "/workspace/opaque-value" },
    });
    const guide = verificationHelp(markup);
    assert.match(guide, /<summary>在天玄应用中核对<\/summary>/);
    assert.match(guide, /「对话」.*天枢.*「会话列表」/);
    assert.match(guide, /「项目」/);
    assert.doesNotMatch(guide, /「最近」|opaque-value|internal-session|example/);
    assert.match(guide, /<bdi>核对一号<\/bdi>/);
    assert.match(guide, /最近消息.*会话状态/);
    assert.match(guide, /未显示运行状态不代表任务结束/);
    assert.match(guide, /无法确认.*请勿重发/);
    assert.doesNotMatch(guide, /<(?:a|button|form|input|script|iframe|img)\b|href=|\/webchat\/api|已停止|已取消|已完成/);
    assert.match(markup, /本页首次待确认/);
    assert.match(markup, /浏览器本地时间/);
    assert.match(markup, /2025-01-01T00:00:00\.000Z/);
    assert.match(markup, /aria-label="发送" disabled/);
    assert.match(markup, /disabled="">批准并继续/);
    assert.doesNotMatch(markup, /aria-label="停止"/);
  }
});

test("verification: distinguish Android project sessions, recent sessions and unknown metadata", () => {
  for (const workspace of ["", "  ", "\n\t", "\u00a0", "\u001c", "\u3000"]) {
    const guide = verificationHelp(render({
      unresolvedSince: 1000, conversation: { id: "A", title: "   ", workspace },
    }));
    assert.match(guide, /「最近」/);
    assert.doesNotMatch(guide, /「项目」/);
    assert.match(guide, /<bdi>新任务<\/bdi>/);
  }
  for (const workspace of ["/workspace/opaque-value", "/former/opaque-value/", "opaque-value", "\ufeff"]) {
    const guide = verificationHelp(render({
      unresolvedSince: 1000, conversation: { id: "A", title: "项目会话", workspace },
    }));
    assert.match(guide, /「项目」/);
    assert.doesNotMatch(guide, /「最近」|opaque-value/);
  }
  for (const conversation of [null, { id: "A" }, { id: "A", workspace: null, title: null },
    { id: "A", workspace: { path: "opaque-value" }, title: 41 }]) {
    const guide = verificationHelp(render({ unresolvedSince: 1000, conversation }));
    assert.match(guide, /「项目」或「最近」/);
    assert.doesNotMatch(guide, /<bdi>|新任务|opaque-value|undefined|null|object Object/);
  }
});

test("verification: title is bounded and isolated as plain text, never a path, ID or control sequence", () => {
  const help = (title: string) => verificationHelp(render({
    unresolvedSince: 1000,
    conversation: { id: "internal-session", title, workspace: "/workspace/opaque-value", lastMessage: "private-message" },
  }));
  const escaped = help("<img src=x> & 同名");
  assert.match(escaped, /<bdi>&lt;img src=x&gt; &amp; 同名<\/bdi>/);
  assert.doesNotMatch(escaped, /<img|internal-session|opaque-value|private-message/);
  const long = help("😀".repeat(65) + "hidden-tail");
  assert.ok(long.includes("<bdi>" + "😀".repeat(64) + "…</bdi>"));
  assert.doesNotMatch(long, /hidden-tail|�/);
  for (const title of ["spoof\u202eend", "spoof\u0000end", "spoof\nend", "spoof\u2067end",
    "spoof\ud800end", "\u200b", "\ufeff"]) {
    assert.doesNotMatch(help(title), /<bdi>|spoof|新任务/);
  }
});

test("verification: network loss and unresolved writes are separate; normal states have no guide", () => {
  const markup = render({ unresolvedSince: 1000, unresolvedReason: "send_uncertain", offline: true });
  verificationHelp(markup);
  assert.match(markup, /实时连接仍中断/);
  assert.match(markup, /发送结果待确认/);
  assert.doesNotMatch(render({ unresolvedSince: 1000 }), /实时连接仍中断/);
  for (const state of [{}, { offline: true }, { activeTaskId: "run" }, { awaitingApproval: true }]) {
    assert.doesNotMatch(render(state), /task-check-guide|本页首次待确认|在天玄应用中核对/);
  }
});

function renderWorkspace(usage: object | null) {
  const { ContextPane } = load("./ContextPane");
  return renderToStaticMarkup(createElement(ContextPane, {
    workspacePath: "/workspace/demo", workspaceItems: [], workspaceFilePath: "/workspace/demo/example",
    workspaceContent: "retained", workspaceDirty: usage !== null, workspaceWriteUsage: usage,
  }));
}

test("workspace panel: exact counts distinguish JSON bytes from UTF-16 units, including the inclusive limit", () => {
  const clean = renderWorkspace(null);
  assert.doesNotMatch(clean, /workspace-save-usage/);
  const markup = renderWorkspace({ jsonUtf8Bytes: 2_097_152, contentUtf16Units: 2_000_000, allowed: true });
  assert.match(markup, /UTF-8 JSON.*含路径和转义.*2,097,152.*2,097,152.*字节/);
  assert.match(markup, /2,000,000.*4,194,304.*UTF-16/);
  assert.match(markup, /aria-label="保存工作区文件"/);
  assert.match(markup, /<textarea[^>]*aria-describedby="workspace-save-usage"/);
  assert.doesNotMatch(markup, /未发送|<button[^>]*primary-small-button[^>]*disabled/);
});

test("workspace panel: oversized or unmeasurable drafts stay editable with a visible reason", () => {
  for (const [jsonUtf8Bytes, contentUtf16Units, reason] of [
    [2_097_153, 2_000_000, "请求体超过 2 MiB"],
    [8_388_700, 4_194_305, "请求体和正文均超限"],
    [null, 7, "无法计算请求大小"],
  ] as const) {
    const markup = renderWorkspace({ jsonUtf8Bytes, contentUtf16Units, allowed: false });
    assert.match(markup, /<button[^>]*primary-small-button[^>]*disabled/);
    assert.match(markup, /role="status"/);
    assert.ok(markup.includes(reason));
    if (jsonUtf8Bytes === 2_097_153) assert.match(markup, /超出 1 字节/);
    if (jsonUtf8Bytes === null) assert.match(markup, /未知.*2,097,152/);
    assert.match(markup, /未发送/);
    assert.match(markup, /草稿仍在编辑器中/);
    assert.doesNotMatch(markup, /<textarea[^>]*disabled/);
    assert.match(markup, />retained<\/textarea>/);
  }
});

test("workspace reads: file errors are visible in the editor without disabling the preserved draft", () => {
  const { ContextPane } = load("./ContextPane");
  const markup = renderToStaticMarkup(createElement(ContextPane, {
    workspacePath: "/workspace/demo", workspaceItems: [], workspaceFilePath: "/workspace/demo/a",
    workspaceContent: "draft", workspaceDirty: true, workspaceFileIssue: "读取失败，编辑器内容未变。",
    workspaceWriteUsage: { jsonUtf8Bytes: 60, contentUtf16Units: 5, allowed: true },
  }));
  assert.match(markup, /role="alert">读取失败，编辑器内容未变。/);
  assert.match(markup, />draft<\/textarea>/);
  assert.doesNotMatch(markup, /<textarea[^>]*disabled|<button[^>]*primary-small-button[^>]*disabled/);
  assert.doesNotMatch(renderWorkspace(null), /role="alert"/);
});

function savePanel(workspaceSaveStatus: string) {
  const { ContextPane } = load("./ContextPane");
  const dirty = workspaceSaveStatus !== "saved";
  return renderToStaticMarkup(createElement(ContextPane, {
    workspacePath: "/workspace/demo", workspaceFilePath: "/workspace/demo/a",
    workspaceItems: [
      { name: "b", path: "/workspace/demo/b", isDirectory: false, childStatus: "ready" },
      { name: "dir", path: "/workspace/demo/dir", isDirectory: true, childStatus: "ready" },
    ],
    workspaceContent: "draft", workspaceDirty: dirty, workspaceFileIssue: "", workspaceSaveStatus,
    workspaceWriteUsage: dirty ? { jsonUtf8Bytes: 60, contentUtf16Units: 5, allowed: true } : null,
  }));
}

test("workspace saves: a pending save locks switching files and saving, not editing or folder navigation", () => {
  const markup = savePanel("saving");
  assert.match(markup, /正在保存/);
  assert.match(markup, /<button[^>]*primary-small-button[^>]*disabled/);
  const rows = markup.match(/<button class="workspace-item"[^>]*>/g)!;
  assert.equal(rows.length, 2);
  assert.match(rows[0], /disabled/);
  assert.doesNotMatch(rows[1], /disabled/);
  assert.doesNotMatch(markup, /<textarea[^>]*disabled|文件已保存/);
});

test("workspace saves: current, earlier and unconfirmed receipts have different inline messages", () => {
  const unknown = savePanel("uncertain");
  assert.match(unknown, /role="alert">上次保存结果待确认/);
  assert.match(unknown, /核对/);
  assert.match(unknown, /再次保存/);
  assert.doesNotMatch(unknown, /文件已保存|保存失败|<textarea[^>]*disabled/);
  const newer = savePanel("newer");
  assert.match(newer, /上一版已保存，当前修改尚未保存/);
  assert.doesNotMatch(newer, /文件已保存|<button[^>]*primary-small-button[^>]*disabled/);
  const saved = savePanel("saved");
  assert.match(saved, /文件已保存/);
  assert.match(saved, /<button[^>]*primary-small-button[^>]*disabled/);
  assert.doesNotMatch(saved, /结果待确认|当前修改尚未保存/);
});

function renderRoots(workspaceItems: object[], workspaceListIssue = "") {
  const { ContextPane } = load("./ContextPane");
  return renderToStaticMarkup(createElement(ContextPane, {
    workspacePath: "/workspace", workspaceItems, workspaceListIssue,
    workspaceFilePath: null, workspaceContent: "", workspaceDirty: false,
    workspaceFileIssue: "", workspaceWriteUsage: null, workspaceSaveStatus: "idle",
  }));
}

test("workspace roots: show only the project label and a usable explanation for each unavailable root", () => {
  const statuses = ["alias", "nested", "shared", "reserved", "duplicate", "invalid", "ready"];
  const markup = renderRoots(statuses.map((rootStatus, index) => ({
    name: "示例" + index, path: "/workspace/private-value-" + index, isDirectory: true, rootStatus,
  })));
  const rows = markup.match(/<button class="workspace-item[^>]*>[\s\S]*?<\/button>/g)!;
  assert.equal(rows.length, 7);
  for (const [index, reason] of ["登记名与目录名不同", "多级项目目录", "共享存储", "共享入口", "项目名或路径重复", "无法核对项目"].entries()) {
    assert.ok(rows[index].includes("示例" + index));
    assert.ok(rows[index].includes(reason));
    assert.match(rows[index], /disabled/);
    assert.match(rows[index], /天玄应用/);
  }
  assert.doesNotMatch(rows[6], /disabled|天玄应用/);
  assert.doesNotMatch(markup, /private-value-|href=|权限不足|申请权限/);
});

test("workspace roots: unavailable root listing and a checked empty list have separate messages", () => {
  const broken = renderRoots([], "无法核对项目列表，请刷新。");
  assert.match(broken, /role="alert">无法核对项目列表/);
  assert.doesNotMatch(broken, /当前工作区为空/);
  assert.match(renderRoots([]), /当前工作区为空/);
});

test("workspace children: visibly explain unavailable entries without exposing the other path or inviting download", () => {
  const { ContextPane } = load("./ContextPane");
  const workspaceItems = ["trailing", "separator", "mismatch", "duplicate", "invalid", "ready"].map((childStatus, i) => ({
    name: "条目" + i, path: i === 5 ? "/workspace/demo/条目5" : "/workspace/hidden-target-" + i,
    isDirectory: false, childStatus,
  }));
  const markup = renderToStaticMarkup(createElement(ContextPane, {
    workspacePath: "/workspace/demo", workspaceItems, workspaceListIssue: "",
    workspaceFilePath: null, workspaceContent: "", workspaceDirty: false,
    workspaceFileIssue: "", workspaceWriteUsage: null, workspaceSaveStatus: "idle",
  }));
  const rows = markup.match(/<button class="workspace-item[^>]*>[\s\S]*?<\/button>/g)!;
  assert.equal(rows.length, 6);
  for (const [index, reason] of ["末尾有空白", "反斜杠", "路径与名称或目录不符", "条目重复", "无法核对条目"].entries()) {
    assert.ok(rows[index].includes(reason));
    assert.match(rows[index], /disabled/);
    assert.match(rows[index], /天玄应用/);
  }
  assert.doesNotMatch(rows[5], /disabled|天玄应用/);
  assert.doesNotMatch(markup, /hidden-target-|href=|申请权限/);
});

test("workspace children: keep the safe row's leading and repeated spaces in the rendered label", () => {
  const { ContextPane } = load("./ContextPane");
  const name = " a  b +%2F";
  const markup = renderToStaticMarkup(createElement(ContextPane, {
    workspacePath: "/workspace/demo", workspaceListIssue: "",
    workspaceItems: [{ name, path: "/workspace/demo/" + name, isDirectory: false, childStatus: "ready" }],
    workspaceFilePath: null, workspaceContent: "", workspaceDirty: false,
    workspaceFileIssue: "", workspaceWriteUsage: null, workspaceSaveStatus: "idle",
  }));
  assert.ok(markup.includes("<span>" + name + "</span>"));
  const css = readFileSync(new URL("../styles.css", import.meta.url), "utf8");
  for (const selector of [".path-button", ".workspace-item span:nth-child(2)", ".workspace-editor-wrap p"]) {
    const rules = css.split(selector + " {")[1].split("}")[0];
    assert.match(rules, /white-space:\s*pre;/);
  }
});

function targetPanel(extra: object) {
  const { ContextPane } = load("./ContextPane");
  return renderToStaticMarkup(createElement(ContextPane, {
    workspacePath: "/workspace/demo", workspaceFilePath: "/workspace/demo/notes.txt",
    workspaceItems: [], workspaceListIssue: "", workspaceContent: "editable",
    workspaceDirty: true, workspaceFileIssue: "", workspaceSaveStatus: "idle",
    workspaceWriteUsage: { allowed: true, jsonUtf8Bytes: 70, contentUtf16Units: 8 },
    workspaceTargetLost: true, ...extra,
  }));
}

test("workspace target: disable save and withdraw the download link, not the editor or the user's text", () => {
  const markup = targetPanel({});
  assert.match(markup, /role="alert">[^<]*无法核对原文件/);
  assert.match(markup, /保存和下载/);
  assert.match(markup, /复制.*重新打开/);
  assert.match(markup, /primary-small-button[^>]*disabled/);
  assert.match(markup, />editable<\/textarea>/);
  assert.doesNotMatch(markup, /<textarea[^>]*disabled|href=|文件已删除|申请权限/);
  const valid = targetPanel({ workspaceTargetLost: false });
  assert.match(valid, /href="\/webchat\/api\/workspaces\/download/);
  assert.doesNotMatch(valid, /无法核对原文件|primary-small-button[^>]*disabled/);
});

test("workspace target: stale in-flight, receipt-only and uncertain states never invite an overwrite", () => {
  for (const [workspaceSaveStatus, pattern] of [
    ["saving", /等待保存回执/], ["receipt_only", /收到保存回执/], ["uncertain", /上次保存结果待确认/],
  ] as const) {
    const markup = targetPanel({ workspaceSaveStatus });
    assert.match(markup, pattern);
    assert.match(markup, /无法核对原文件/);
    assert.match(markup, /primary-small-button[^>]*disabled/);
    assert.doesNotMatch(markup, /文件已保存|上一版已保存|再次保存|决定是否覆盖|href=|<textarea[^>]*disabled/);
  }
});

test("workspace switch: display the original project separately from the project being browsed", () => {
  const other = targetPanel({
    workspacePath: "/workspace/other", workspaceTargetLost: false,
    workspaceProjectContext: { source: "demo", current: "other" },
  });
  assert.match(other, /role="status">[^<]*浏览.*「other」.*原项目「demo」/);
  assert.match(other, /保存和下载/);
  assert.match(other, /href="\/webchat\/api\/workspaces\/download\?path=%2Fworkspace%2Fdemo%2Fnotes\.txt/);
  assert.doesNotMatch(other, /primary-small-button[^>]*disabled|无法核对原文件/);
  const root = targetPanel({
    workspacePath: "/workspace", workspaceTargetLost: false,
    workspaceProjectContext: { source: "demo", current: null },
  });
  assert.match(root, /项目列表.*原项目「demo」/);
  assert.doesNotMatch(root, /正在浏览项目「null」|正在浏览项目「undefined」/);
});

test("workspace switch: never show a usable destination notice for a target already lost", () => {
  const markup = targetPanel({
    workspacePath: "/workspace/other", workspaceTargetLost: true,
    workspaceProjectContext: { source: "demo", current: "other" },
  });
  assert.match(markup, /无法核对原文件/);
  assert.doesNotMatch(markup, /原项目「demo」|正在浏览项目|href=/);
});

test("workspace UTF-16: the first invalid position is visible and the editor stays enabled", () => {
  for (const index of [0, 2, 8193]) {
    const html = renderWorkspace({ allowed: false, unpairedSurrogateAt: index,
      contentUtf16Units: index + 1, jsonUtf8Bytes: 66 + index });
    assert.match(html, /primary-small-button[^>]*aria-describedby="workspace-save-usage"[^>]*disabled/);
    assert.match(html, /<textarea[^>]*aria-describedby="workspace-save-usage"[^>]*>retained<\/textarea>/);
    assert.doesNotMatch(html, /<textarea[^>]*disabled|超过 2 MiB|超限|缩短内容|无法计算请求大小/);
    const message = html.match(/<strong role="status">([^<]+)<\/strong>/)?.[1] ?? "";
    assert.match(message, /不完整的字符/);
    assert.ok(message.includes("第 " + (index + 1).toLocaleString("zh-CN") + " 个 UTF-16 单元"));
    assert.match(message, /问号.*未发送.*草稿.*重新输入.*手动保存/);
    assert.doesNotMatch(message, /retained|example|workspace|保存成功/);
  }
});

test("workspace UTF-16: a second size problem does not obscure the encoding issue or previous uncertainty", () => {
  for (const [jsonUtf8Bytes, reason] of [[null, "无法计算请求大小"], [2_097_153, "请求体超过 2 MiB"],
    [4_194_400, "请求体和正文均超限"]] as const) {
    const html = targetPanel({ workspaceTargetLost: false, workspaceSaveStatus: "uncertain",
      workspaceWriteUsage: { allowed: false, unpairedSurrogateAt: 1, jsonUtf8Bytes,
        contentUtf16Units: jsonUtf8Bytes === 4_194_400 ? 4_194_305 : 2 } });
    assert.match(html, /不完整的字符/);
    assert.ok(html.includes(reason));
    assert.match(html, /上次保存结果待确认/);
    assert.match(html, /primary-small-button[^>]*disabled/);
    assert.doesNotMatch(html, /<textarea[^>]*disabled|文件已保存/);
  }
  const repaired = renderWorkspace({ allowed: true, unpairedSurrogateAt: null,
    contentUtf16Units: 2, jsonUtf8Bytes: 64 });
  assert.doesNotMatch(repaired, /不完整的字符|问号|未发送|primary-small-button[^>]*disabled/);
});

// Inspect the real ContextPane element, including its own row/button callbacks.
// The only surrounding markup is a status caption for the isolated preview.
const previewDirectory = "/workspace/demo";
type Preview = ReturnType<typeof readonlyPreview>;
type PreviewAccess = Awaited<ReturnType<PreviewEntry["acquire"]>>;

function previewRow(name: string): PreviewEntry["row"] {
  const { reviewWorkspaceChildren } = load("../workspaceChildren");
  const [row] = reviewWorkspaceChildren(previewDirectory, [
    { name, path: previewDirectory + "/" + name, isDirectory: false },
  ]);
  return row;
}

function previewEntry(name: string, acquire: PreviewEntry["acquire"]): PreviewEntry {
  return { row: previewRow(name), acquire };
}

function previewSource(bytes: Uint8Array) {
  const { boundary, fixture } = syntheticUtf8File(bytes, limits);
  let opens = 0;
  const access = { kind: "reader" as const, reader: {
    open() { opens++; return boundary.open(); },
    editorText: boundary.editorText,
  } } satisfies PreviewAccess;
  return { access, fixture, opens: () => opens };
}

function workspaceControls(tree: any) {
  const controls: any[] = [];
  function walk(value: any) {
    if (Array.isArray(value)) { value.forEach(walk); return; }
    if (!value?.props) return;
    if (value.type === "button" || value.type === "textarea") controls.push(value);
    walk(value.props.children);
  }
  walk(tree);
  const rows = controls.filter(node => node.props.className?.startsWith("workspace-item"));
  const save = controls.find(node => node.props.className === "primary-small-button");
  const editor = controls.find(node => node.type === "textarea");
  return { controls, rows, save, editor };
}

function previewScreen(session: Preview) {
  const { ContextPane } = load("./ContextPane");
  const { kind, caption, pane } = session.snapshot();
  const tree = ContextPane(pane);
  const markup = renderToStaticMarkup(createElement("section", { "aria-label": "只读预览" },
    caption && createElement("p", { role: "status" }, caption), tree));
  const { controls, rows, save, editor } = workspaceControls(tree);
  assert.equal(save.props.disabled, true);
  assert.equal(editor.props.disabled, true);
  assert.equal(pane.workspaceFilePath, null);
  assert.match(markup, /<button[^>]*aria-label="保存工作区文件"[^>]*disabled/);
  assert.match(markup, /<textarea[^>]*disabled/);
  assert.doesNotMatch(markup, /href=|下载文件|workspace-save-usage|无法核对原文件|已保存|再次保存|申请权限/);
  return { kind, markup, pane, controls, rows, save, editor };
}

test("workspace preview: only an explicit real file-row click opens a read-only view", async () => {
  const source = previewSource(new TextEncoder().encode("A\ufffdB🙂"));
  let requests = 0;
  const session = readonlyPreview(previewDirectory, [
    previewEntry("sample.txt", async () => { requests++; return source.access; }),
  ]);
  const idle = previewScreen(session);
  assert.equal(idle.kind, "idle");
  assert.match(idle.markup, /只读预览：请选择文件/);
  for (const node of idle.controls) {
    if (!idle.rows.includes(node) && node.type === "button") node.props.onClick();
  }
  previewScreen(session);
  assert.equal(requests, 0);
  assert.equal(source.opens(), 0);
  const opening = idle.rows[0].props.onClick();
  assert.equal(requests, 1);
  assert.equal(previewScreen(session).kind, "opening");
  assert.equal(source.opens(), 0);
  await opening;
  const opened = previewScreen(session);
  assert.equal(opened.kind, "opened");
  assert.match(opened.markup, /role="status">只读预览：sample\.txt。不可编辑、保存或下载。/);
  assert.doesNotMatch(opened.markup, /role="alert"/);
  assert.match(opened.markup, /A�B🙂<\/textarea>/);
  opened.editor.props.onChange({ target: { value: "discarded edit" } });
  opened.save.props.onClick();
  assert.equal(previewScreen(session).editor.props.value, "A\ufffdB🙂");
  assert.equal(source.fixture.stages(), 0);
  assert.equal(requests, 1);
  assert.equal(source.opens(), 1);
});

test("workspace preview: denied, invalid original and unsupported are visibly distinct from success", async () => {
  const invalid = previewSource(Uint8Array.of(0xed, 0xa0, 0x80));
  const cases: Array<[PreviewAccess, string, RegExp]> = [
    [{ kind: "denied" }, "denied", /没有读取权限/],
    [invalid.access, "invalid", /原文未通过 UTF-8 严格校验/],
    [{ kind: "unsupported" }, "unsupported", /暂不支持经过验证的只读预览/],
  ];
  for (const [grant, expected, message] of cases) {
    const session = readonlyPreview(previewDirectory, [previewEntry("item", async () => grant)]);
    await previewScreen(session).rows[0].props.onClick();
    const failed = previewScreen(session);
    assert.equal(failed.kind, expected);
    assert.match(failed.markup, message);
    assert.match(failed.markup, /role="alert"/);
    assert.equal(failed.editor.props.value, "");
    assert.doesNotMatch(failed.markup, /�|空文件|不可编辑、保存或下载|错误码/);
    failed.save.props.onClick();
    assert.equal(previewScreen(session).kind, expected);
  }
  assert.equal(invalid.opens(), 1);
  assert.equal(invalid.fixture.stages(), 0);
});

test("workspace preview: empty, literal replacement, BOM and markup stay text, not approval signals", async () => {
  for (const text of ["", "\ufffd", "\ufeff\ufeff🙂", "<b>&</b></textarea><script>"]) {
    const source = previewSource(new TextEncoder().encode(text));
    const session = readonlyPreview(previewDirectory, [previewEntry("A&B.txt", async () => source.access)]);
    await previewScreen(session).rows[0].props.onClick();
    const view = previewScreen(session);
    assert.equal(view.kind, "opened");
    assert.equal(view.editor.props.value, text);
    assert.equal(view.markup.includes("（空文件）"), text === "");
    assert.match(view.markup, /只读预览：A&amp;B\.txt/);
    assert.doesNotMatch(view.markup, /<script>|role="alert"/);
    assert.equal(source.fixture.stages(), 0);
  }
});

test("workspace preview: legacy text, self-declared verification and a forged ticket cannot populate the pane", async () => {
  const source = previewSource(new TextEncoder().encode("private"));
  for (const payload of [undefined, null, { content: "private" }, { saved: true },
    { kind: "checked", verified: true, content: "private" }]) {
    const session = readonlyPreview(previewDirectory, [
      previewEntry("item", async () => payload as any),
    ]);
    await previewScreen(session).rows[0].props.onClick();
    const view = previewScreen(session);
    assert.equal(view.kind, "unsupported");
    assert.doesNotMatch(view.markup, /private/);
  }
  assert.equal(source.access.kind, "reader");
  const session = readonlyPreview(previewDirectory, [previewEntry("item", async () => ({
    kind: "reader", reader: { open: () => ({ kind: "checked" }), editorText: source.access.reader.editorText },
  }))]);
  await previewScreen(session).rows[0].props.onClick();
  assert.equal(previewScreen(session).kind, "stale");
  assert.equal(previewScreen(session).editor.props.value, "");
  assert.equal(source.opens(), 0);
});

test("workspace preview: the previous body is cleared on selection, including permission denial and errors", async () => {
  const source = previewSource(new TextEncoder().encode("hidden-previous"));
  for (const reject of [true, false]) {
    const answer = Promise.withResolvers<PreviewAccess>();
    const session = readonlyPreview(previewDirectory, [
      previewEntry("a", async () => source.access), previewEntry("b", () => answer.promise),
    ]);
    await previewScreen(session).rows[0].props.onClick();
    const a = previewScreen(session);
    assert.match(a.markup, /hidden-previous/);
    const pending = a.rows[1].props.onClick();
    const waiting = previewScreen(session);
    assert.equal(waiting.kind, "opening");
    assert.doesNotMatch(waiting.markup, /hidden-previous/);
    if (reject) answer.reject(new Error("private failure: /hidden-path"));
    else answer.resolve({ kind: "denied" });
    await pending;
    const b = previewScreen(session);
    assert.equal(b.kind, reject ? "failed" : "denied");
    assert.doesNotMatch(b.markup, /hidden-previous|private failure|hidden-path/);
    assert.equal(b.editor.props.value, "");
  }
});

test("workspace preview: an A to B to A race only opens the last explicitly selected source", async () => {
  const first = Promise.withResolvers<PreviewAccess>();
  const second = Promise.withResolvers<PreviewAccess>();
  const retired = previewSource(new TextEncoder().encode("old"));
  const current = previewSource(new TextEncoder().encode("current"));
  let visits = 0;
  const session = readonlyPreview(previewDirectory, [
    previewEntry("a", async () => ++visits === 1 ? first.promise : current.access),
    previewEntry("b", () => second.promise),
  ]);
  const oldA = previewScreen(session).rows[0].props.onClick();
  const oldB = previewScreen(session).rows[1].props.onClick();
  await previewScreen(session).rows[0].props.onClick();
  first.resolve(retired.access);
  second.reject(new Error("ignored"));
  await Promise.all([oldA, oldB]);
  const result = previewScreen(session);
  assert.equal(result.kind, "opened");
  assert.equal(result.editor.props.value, "current");
  assert.equal(retired.opens(), 0);
  assert.equal(current.opens(), 1);
});

test("workspace preview: stale rows, folders, blocked entries and callbacks after close have no access", async () => {
  let count = 0;
  const acquire = async (): Promise<PreviewAccess> => { count++; return { kind: "denied" }; };
  const item = previewEntry("example", acquire);
  const session = readonlyPreview(previewDirectory, [item, previewEntry("trailing ", acquire),
    { row: { ...item.row, name: "dir", path: previewDirectory + "/dir", isDirectory: true }, acquire }]);
  const old = previewScreen(session);
  await old.pane.onWorkspaceItem({ ...old.pane.workspaceItems[0] });
  await old.pane.onWorkspaceItem(item.row);
  await old.rows[1].props.onClick();
  await old.rows[2].props.onClick();
  assert.equal(old.rows[1].props.disabled, true);
  session.close();
  await old.rows[0].props.onClick();
  assert.equal(count, 0);
  assert.equal(previewScreen(session).rows.length, 0);
});

test("workspace preview: closing during acquisition or replacing checked bytes never reopens automatically", async () => {
  const source = previewSource(new TextEncoder().encode("previous"));
  const later = Promise.withResolvers<PreviewAccess>();
  const session = readonlyPreview(previewDirectory, [previewEntry("a", () => later.promise)]);
  const pending = previewScreen(session).rows[0].props.onClick();
  session.close();
  later.resolve(source.access);
  await pending;
  assert.equal(source.opens(), 0);
  const reopened = readonlyPreview(previewDirectory, [previewEntry("a", async () => source.access)]);
  await previewScreen(reopened).rows[0].props.onClick();
  assert.equal(previewScreen(reopened).editor.props.value, "previous");
  source.fixture.replace(Uint8Array.of(0x80));
  const stale = previewScreen(reopened);
  assert.equal(stale.kind, "stale");
  assert.match(stale.markup, /读取已失效/);
  assert.doesNotMatch(stale.markup, /previous/);
  assert.equal(source.opens(), 1);
  await stale.rows[0].props.onClick();
  assert.equal(previewScreen(reopened).kind, "invalid");
  assert.equal(source.opens(), 2);
  assert.equal(source.fixture.stages(), 0);
});

test("workspace preview: a read limit is not a permission failure or a corrupt-text verdict", async () => {
  const source = previewSource(new Uint8Array(limits.fileReadBytes + 1));
  const session = readonlyPreview(previewDirectory, [previewEntry("large", async () => source.access)]);
  await previewScreen(session).rows[0].props.onClick();
  const view = previewScreen(session);
  assert.equal(view.kind, "tooLarge");
  assert.match(view.markup, /超过只读预览的大小限制/);
  assert.doesNotMatch(view.markup, /UTF-8 严格校验|没有读取权限|空文件/);
  assert.equal(source.opens(), 1);
  assert.equal(source.fixture.stages(), 0);
});

test("workspace preview: opening depends on an explicit trusted reader, not a previous successful selection", async () => {
  const source = previewSource(new TextEncoder().encode("must disappear"));
  let answer: PreviewAccess = source.access;
  let decisions = 0;
  const session = readonlyPreview(previewDirectory, [
    previewEntry("same.txt", async () => { decisions++; return answer; }),
  ]);
  await previewScreen(session).rows[0].props.onClick();
  assert.equal(previewScreen(session).editor.props.value, "must disappear");
  assert.equal(source.opens(), 1);
  for (const kind of ["denied", "unsupported"] as const) {
    answer = { ...source.access, kind };
    await previewScreen(session).rows[0].props.onClick();
    const blocked = previewScreen(session);
    assert.equal(blocked.kind, kind);
    assert.equal(blocked.editor.props.value, "");
    assert.doesNotMatch(blocked.markup, /must disappear/);
    assert.equal(source.opens(), 1);
    blocked.save.props.onClick();
  }
  assert.equal(decisions, 3);
  assert.equal(source.fixture.stages(), 0);
});

// Display-only mapping. An issue wins over any stale or empty editor content.
function previewDisplay({ kind, caption, pane }: ReturnType<Preview["snapshot"]>) {
  return pane.workspaceFileIssue
    ? { issue: pane.workspaceFileIssue }
    : { caption, text: kind === "opened" ? pane.workspaceContent : null };
}

function displayedPreview(session: Preview, extra: object = {}) {
  const { ContextPane } = load("./ContextPane");
  const snapshot = session.snapshot();
  const tree = ContextPane({ ...snapshot.pane, ...extra, workspacePreview: previewDisplay(snapshot) });
  const markup = renderToStaticMarkup(tree);
  const { rows, editor, save } = workspaceControls(tree);
  assert.equal(save, undefined);
  assert.equal(editor.props.onChange, undefined);
  assert.equal(editor.props.readOnly, true);
  assert.equal(editor.props.disabled, snapshot.kind !== "opened");
  assert.equal(editor.props["aria-label"], "只读预览正文");
  assert.equal(editor.props["aria-describedby"], "workspace-preview-note");
  assert.equal(markup.match(/id="workspace-preview-note"/g)?.length, 1);
  assert.match(markup, /<textarea[^>]*readonly=""/i);
  assert.doesNotMatch(markup, /选择文件以查看或编辑|href=|下载文件|workspace-save-usage|保存工作区文件/);
  return { kind: snapshot.kind, markup, editor, rows };
}

test("workspace preview prop: omission leaves the existing editor and save and download actions intact", () => {
  const { ContextPane } = load("./ContextPane");
  const actions: string[] = [];
  const props = {
    ...readonlyPreview(previewDirectory, []).snapshot().pane,
    workspaceFilePath: previewDirectory + "/a", workspaceContent: "draft", workspaceDirty: true,
    workspaceWriteUsage: { allowed: true, jsonUtf8Bytes: 60, contentUtf16Units: 5 },
    onWorkspaceContent: (value: string) => actions.push(value), onWorkspaceSave: () => actions.push("saved"),
  };
  const tree = ContextPane(props);
  const markup = renderToStaticMarkup(tree);
  assert.equal(markup, renderToStaticMarkup(ContextPane({ ...props, workspacePreview: undefined })));
  assert.match(markup, /href="\/webchat\/api\/workspaces\/download\?path=%2Fworkspace%2Fdemo%2Fa&amp;token="/);
  assert.match(markup, /workspace-save-usage/);
  assert.doesNotMatch(markup, /只读预览|readonly=|workspace-preview-note/i);
  const { editor, save } = workspaceControls(tree);
  assert.equal(editor.props.disabled, false);
  assert.equal(editor.props.value, "draft");
  assert.equal(save.props.disabled, false);
  editor.props.onChange({ target: { value: "new" } });
  save.props.onClick();
  assert.deepEqual(actions, ["new", "saved"]);
});

test("workspace preview prop: explicit selection moves from idle and waiting to a labelled read-only text area", async () => {
  const source = previewSource(new TextEncoder().encode("A\ufffdB🙂"));
  const session = readonlyPreview(previewDirectory, [previewEntry("a", async () => source.access)]);
  const idle = displayedPreview(session);
  assert.match(idle.markup, /role="status">只读预览：请选择文件。/);
  assert.equal(source.opens(), 0);
  const pending = idle.rows[0].props.onClick();
  const waiting = displayedPreview(session);
  assert.match(waiting.markup, /role="status">正在打开只读预览。/);
  assert.equal(waiting.editor.props.value, "");
  await pending;
  const opened = displayedPreview(session);
  assert.match(opened.markup, /role="status">只读预览：a。不可编辑、保存或下载。/);
  assert.doesNotMatch(opened.markup, /role="alert"|<textarea[^>]*disabled/);
  assert.equal(opened.editor.props.value, "A\ufffdB🙂");
  assert.equal(source.opens(), 1);
  assert.equal(source.fixture.stages(), 0);
});

test("workspace preview prop: an empty success remains enabled; names and text stay escaped", async () => {
  for (const text of ["", "\ufeff</textarea><script>"]) {
    const source = previewSource(new TextEncoder().encode(text));
    const session = readonlyPreview(previewDirectory, [previewEntry("A&B.txt", async () => source.access)]);
    await displayedPreview(session).rows[0].props.onClick();
    const result = displayedPreview(session);
    assert.equal(result.editor.props.value, text);
    assert.equal(result.markup.includes("（空文件）"), text === "");
    assert.match(result.markup, /只读预览：A&amp;B\.txt/);
    assert.doesNotMatch(result.markup, /<script>|<textarea[^>]*disabled|role="alert"/);
  }
});

test("workspace preview prop: denied, invalid, unsupported and stale are alerts without previous text", async () => {
  const source = previewSource(new TextEncoder().encode("previous text"));
  const invalid = previewSource(Uint8Array.of(0x80));
  const cases: [PreviewAccess, RegExp][] = [
    [{ kind: "denied" }, /没有读取权限/],
    [invalid.access, /原文未通过 UTF-8 严格校验/],
    [{ kind: "unsupported" }, /暂不支持经过验证的只读预览/],
    [source.access, /这次读取已失效/],
  ];
  for (const [access, reason] of cases) {
    const session = readonlyPreview(previewDirectory, [previewEntry("a", async () => access)]);
    await displayedPreview(session).rows[0].props.onClick();
    if (access === source.access) source.fixture.replace(Uint8Array.of(0x80));
    const view = displayedPreview(session, { workspaceContent: "stale draft" });
    assert.match(view.markup, /role="alert">只读预览：/);
    assert.match(view.markup, reason);
    assert.equal(view.editor.props.value, "");
    assert.doesNotMatch(view.markup, /previous text|stale draft|空文件|role="status"/);
  }
});

test("workspace preview prop: stale writable props cannot expose a target, handlers, or draft notices", async () => {
  const source = previewSource(new TextEncoder().encode("preview body"));
  const session = readonlyPreview(previewDirectory, [previewEntry("a", async () => source.access)]);
  await displayedPreview(session).rows[0].props.onClick();
  for (const workspaceTargetLost of [true, false]) {
    const result = displayedPreview(session, {
      workspaceFilePath: previewDirectory + "/a", workspaceContent: "hidden draft", workspaceDirty: true,
      workspaceFileIssue: "old warning", workspaceTargetLost, workspaceSaveStatus: "uncertain",
      workspaceProjectContext: { source: "old project", current: "elsewhere" },
      workspaceWriteUsage: { allowed: true, jsonUtf8Bytes: 70, contentUtf16Units: 8 },
      onWorkspaceContent: assert.fail, onWorkspaceSave: assert.fail,
    });
    assert.equal(result.editor.props.value, "preview body");
    assert.doesNotMatch(result.markup, /hidden draft|old warning|old project|无法核对原文件|待确认|workspace-item active/);
  }
  assert.equal(source.fixture.stages(), 0);
});

// Render exactly what the controller returns; no edits to the props in this helper.
function controlledPanel(controller: ReturnType<typeof workspacePreviewController>) {
  const state = controller.snapshot();
  assert.ok(state);
  const tree = load("./ContextPane").ContextPane(state.pane);
  const { rows, editor, save } = workspaceControls(tree);
  const markup = renderToStaticMarkup(tree);
  assert.equal(editor.props.readOnly, true);
  assert.equal(editor.props.onChange, undefined);
  assert.equal(save, undefined);
  assert.doesNotMatch(markup, /href=|保存工作区文件|workspace-save-usage|选择文件以查看或编辑/);
  return { ...state, rows, editor, markup };
}

test("preview controller: only a row click publishes opening and checked text, never a draft", async () => {
  const source = previewSource(new TextEncoder().encode("A\ufffdB"));
  const observed: string[] = [];
  const controller = workspacePreviewController(previewDirectory, [
    previewEntry("a", async () => source.access),
  ], () => observed.push(controller.snapshot()!.kind));
  const idle = controlledPanel(controller);
  idle.pane.onWorkspaceRefresh();
  idle.pane.onWorkspaceSave();
  assert.equal(source.opens(), 0);
  assert.deepEqual(observed, []);
  const pending = idle.rows[0].props.onClick();
  assert.equal(controlledPanel(controller).kind, "opening");
  await pending;
  const view = controlledPanel(controller);
  assert.deepEqual(observed, ["opening", "opened"]);
  assert.equal(view.pane.workspaceContent, "");
  assert.equal(view.pane.workspaceFilePath, null);
  assert.equal(view.pane.workspaceWriteUsage, null);
  assert.equal(view.editor.props.value, "A\ufffdB");
  assert.equal(view.cancel, null);
  assert.equal(source.opens(), 1);
  assert.equal(source.fixture.stages(), 0);
});

test("preview controller: cancelling a pending read retires its rows before signalling an uncooperative driver", async () => {
  const late = Promise.withResolvers<PreviewAccess>();
  const old = previewSource(new TextEncoder().encode("older"));
  const next = previewSource(new Uint8Array());
  let calls = 0;
  let aborted = 0;
  const controller = workspacePreviewController(previewDirectory, [{
    row: previewRow("a"), acquire: signal => {
      if (++calls > 1) return Promise.resolve(next.access);
      signal.addEventListener("abort", () => { aborted++; void first.rows[0].props.onClick(); });
      return late.promise;
    },
  }]);
  const first = controlledPanel(controller);
  const pending = first.rows[0].props.onClick();
  const cancel = controlledPanel(controller).cancel;
  assert.ok(cancel);
  assert.equal(cancel(), true);
  assert.equal(cancel(), false);
  assert.equal(aborted, 1);
  assert.equal(controlledPanel(controller).kind, "idle");
  await first.rows[0].props.onClick();
  assert.equal(calls, 1);
  await controlledPanel(controller).rows[0].props.onClick();
  late.resolve(old.access);
  await pending;
  const now = controlledPanel(controller);
  assert.match(now.markup, /空文件/);
  assert.doesNotMatch(now.markup, /older/);
  assert.equal(old.opens(), 0);
  assert.equal(next.opens(), 1);
});

test("preview controller: stale cancel and late success or failure cannot displace A to B to A", async () => {
  const requests = Array.from({ length: 3 }, () => Promise.withResolvers<PreviewAccess>());
  const signals: AbortSignal[] = [];
  const old = previewSource(new TextEncoder().encode("old"));
  const last = previewSource(new TextEncoder().encode("last"));
  const states: string[] = [];
  const controller = workspacePreviewController(previewDirectory, ["a", "b"].map(name => ({
    row: previewRow(name), acquire(signal: AbortSignal) { return requests[signals.push(signal) - 1].promise; },
  })), () => states.push(controller.snapshot()!.kind));
  const a = controlledPanel(controller).rows[0].props.onClick();
  const first = controlledPanel(controller);
  const b = first.rows[1].props.onClick();
  const second = controlledPanel(controller);
  const current = second.rows[0].props.onClick();
  const latest = controlledPanel(controller);
  assert.equal(first.cancel!(), false);
  assert.equal(second.cancel!(), false);
  assert.deepEqual(signals.map(s => s.aborted), [true, true, false]);
  requests[2].resolve(last.access);
  await current;
  assert.equal(latest.cancel!(), false);
  requests[0].resolve(old.access);
  requests[1].reject(new Error("ignored"));
  await Promise.all([a, b]);
  assert.deepEqual(states, ["opening", "opening", "opening", "opened"]);
  assert.equal(controlledPanel(controller).editor.props.value, "last");
  assert.equal(old.opens(), 0);
  assert.equal(last.opens(), 1);
});

test("preview controller: forged rows and folders cannot abort a pending request, close retires it", async () => {
  const pending = Promise.withResolvers<PreviewAccess>();
  const signals: AbortSignal[] = [];
  let notifications = 0;
  const controller = workspacePreviewController(previewDirectory, [
    previewRow("a"), previewRow("bad "), { ...previewRow("folder"), isDirectory: true },
  ].map(row => ({ row, acquire(signal: AbortSignal) { signals.push(signal); return pending.promise; } })),
  () => { notifications++; });
  const view = controlledPanel(controller);
  const current = view.rows[0].props.onClick();
  const cancel = controlledPanel(controller).cancel;
  await view.pane.onWorkspaceItem({ ...view.pane.workspaceItems[0] });
  await view.rows[1].props.onClick();
  await view.rows[2].props.onClick();
  assert.equal(signals.length, 1);
  assert.equal(signals[0].aborted, false);
  controller.close();
  controller.close();
  assert.equal(signals[0].aborted, true);
  assert.equal(cancel!(), false);
  await view.rows[0].props.onClick();
  pending.reject(new Error("late failure"));
  await current;
  assert.equal(controller.snapshot(), null);
  assert.equal(signals.length, 1);
  assert.equal(notifications, 1);
});

test("preview controller: denial, invalid original and unsupported are not editable empty files", async () => {
  const invalid = previewSource(Uint8Array.of(0x80));
  for (const access of [{ kind: "denied" }, invalid.access, { kind: "unsupported" }] as const) {
    const controller = workspacePreviewController(previewDirectory, [previewEntry("a", async () => access)]);
    await controlledPanel(controller).rows[0].props.onClick();
    const result = controlledPanel(controller);
    assert.equal(result.kind, access.kind === "reader" ? "invalid" : access.kind);
    assert.equal(result.editor.props.disabled, true);
    assert.equal(result.editor.props.value, "");
    assert.equal(result.pane.workspaceFileIssue, "");
    assert.match(result.markup, /role="alert">只读预览：/);
    assert.doesNotMatch(result.markup, /空文件|申请权限/);
  }
});

test("preview controller: an abort listener or a retired render cannot silently restart the prior choice", async () => {
  const late = Promise.withResolvers<PreviewAccess>();
  const old = previewSource(new TextEncoder().encode("old"));
  const chosen = previewSource(new TextEncoder().encode("chosen"));
  let calls = 0;
  const controller = workspacePreviewController(previewDirectory, [{
    row: previewRow("a"), acquire(signal) {
      if (++calls > 1) return Promise.resolve(old.access);
      signal.addEventListener("abort", () => { void waiting.rows[0].props.onClick(); });
      return late.promise;
    },
  }, previewEntry("b", async () => chosen.access)]);
  const before = controlledPanel(controller);
  const a = before.rows[0].props.onClick();
  const waiting = controlledPanel(controller);
  await waiting.rows[1].props.onClick();
  late.resolve(old.access);
  await a;
  await before.rows[0].props.onClick();
  await waiting.rows[0].props.onClick();
  assert.equal(calls, 1);
  assert.equal(old.opens(), 0);
  assert.equal(controlledPanel(controller).editor.props.value, "chosen");
});

test("preview host: a checked label or another reader's receipt is not an issued receipt", async () => {
  const local = previewSource(new TextEncoder().encode("private"));
  const other = previewSource(new TextEncoder().encode("unrelated"));
  for (const receipt of [{ kind: "checked" } as const, other.access.reader.open()]) {
    const controller = workspacePreviewController(previewDirectory, [previewEntry("a", async () => ({
      kind: "reader", reader: { open: () => receipt, editorText: local.access.reader.editorText },
    }))]);
    await controlledPanel(controller).rows[0].props.onClick();
    const rejected = controlledPanel(controller);
    assert.equal(rejected.kind, "stale");
    assert.doesNotMatch(rejected.markup, /private|unrelated/);
    assert.equal(rejected.editor.props.value, "");
  }
});

test("preview host: failed receipt verification is final for that opening, not a transient display gap", async () => {
  for (const failure of ["missing", "throws", "not-text"]) {
    const source = previewSource(new TextEncoder().encode("private"));
    let checks = 0;
    const controller = workspacePreviewController(previewDirectory, [previewEntry("a", async () => ({
      kind: "reader", reader: {
        open: source.access.reader.open,
        editorText(receipt: unknown) {
          if (++checks !== 2) return source.access.reader.editorText(receipt);
          if (failure === "throws") throw new Error("private failure");
          if (failure === "not-text") return { content: "private" } as any;
          return null;
        },
      },
    }))]);
    await controlledPanel(controller).rows[0].props.onClick();
    assert.equal(controlledPanel(controller).editor.props.value, "private");
    const stale = controlledPanel(controller);
    assert.equal(stale.kind, "stale");
    assert.doesNotMatch(stale.markup, /private/);
    assert.equal(controlledPanel(controller).kind, "stale");
    assert.equal(checks, 2);
    await stale.rows[0].props.onClick();
    assert.equal(controlledPanel(controller).editor.props.value, "private");
    assert.equal(source.opens(), 2);
    assert.equal(source.fixture.stages(), 0);
  }
});

test("preview host: dismissal during the opening notification never invokes acquisition", async () => {
  let acquisitions = 0;
  const controller = workspacePreviewController(previewDirectory, [
    previewEntry("a", async () => { acquisitions++; return { kind: "denied" }; }),
  ], () => { controller.snapshot()?.cancel?.(); });
  await controlledPanel(controller).rows[0].props.onClick();
  assert.equal(acquisitions, 0);
  assert.equal(controlledPanel(controller).kind, "idle");
});

test("preview host: a render before receipt invalidation cannot reopen the file", async () => {
  const source = previewSource(new TextEncoder().encode("old"));
  const controller = workspacePreviewController(previewDirectory, [previewEntry("a", async () => source.access)]);
  await controlledPanel(controller).rows[0].props.onClick();
  const previous = controlledPanel(controller);
  source.fixture.replace(new TextEncoder().encode("new"));
  const stale = controlledPanel(controller);
  assert.equal(stale.kind, "stale");
  await previous.rows[0].props.onClick();
  assert.equal(source.opens(), 1);
  await stale.rows[0].props.onClick();
  assert.equal(controlledPanel(controller).editor.props.value, "new");
});

test("preview host: closing while a receipt is checked suppresses even a valid return value", async () => {
  const source = previewSource(new TextEncoder().encode("retired text"));
  const controller = workspacePreviewController(previewDirectory, [previewEntry("a", async () => ({
    kind: "reader", reader: {
      open: source.access.reader.open,
      editorText(receipt: unknown) {
        controller.close();
        return source.access.reader.editorText(receipt);
      },
    },
  }))]);
  await controlledPanel(controller).rows[0].props.onClick();
  assert.equal(controller.snapshot(), null);
});

// A synthetic host owns the most recently painted ContextPane. Unlike a check
// of controller.snapshot(), reading the screen never asks the controller again.
const { default: SafeWorkspacePreview, mountPreviewHost } = load("./SafeWorkspacePreview");
function previewSurface(entries: readonly WorkspacePreviewEntry[]) {
  const events = previewSurfaceEvents();
  let paints = 0;
  let screen: { markup: string; rows: any[]; editor: any; save: any } | null = null;
  const host = mountPreviewHost(previewDirectory, entries, events.surface, (pane: object | null) => {
    paints++;
    if (!pane) { screen = null; return; }
    const tree = load("./ContextPane").ContextPane(pane);
    const { rows, editor, save } = workspaceControls(tree);
    screen = { markup: renderToStaticMarkup(tree), rows, editor, save };
  });
  return {
    ...host, ...events, ...events.surface,
    screen: () => screen, paints: () => paints,
  };
}

test("preview surface: explicit opening keeps strict UTF-8 text read-only, while invalid input stays blank", async () => {
  const valid = previewSource(Uint8Array.of(0xEF, 0xBB, 0xBF, 0xEF, 0xBF, 0xBD));
  const invalid = previewSource(Uint8Array.of(0xED, 0xA0, 0x80));
  const host = previewSurface([
    previewEntry("a", async () => valid.access), previewEntry("b", async () => invalid.access),
  ]);
  assert.equal(host.screen(), null);
  assert.equal(host.enter(), true);
  assert.equal(host.enter(), false);
  assert.equal(valid.opens(), 0);
  await host.screen()!.rows[0].props.onClick();
  const shown = host.screen()!;
  assert.equal(shown.editor.props.value, "\ufeff\ufffd");
  assert.equal(shown.editor.props.readOnly, true);
  assert.equal(shown.editor.props.onChange, undefined);
  assert.equal(shown.save, undefined);
  assert.doesNotMatch(shown.markup, /href=|workspace-save-usage/);
  await shown.rows[1].props.onClick();
  assert.match(host.screen()!.markup, /原文未通过 UTF-8 严格校验/);
  assert.equal(host.screen()!.editor.props.value, "");
  assert.equal(valid.fixture.stages() + invalid.fixture.stages(), 0);
  host.exit();
});

test("preview surface: blur withdraws the last paint; focus does not restore it or re-open a file", async () => {
  const source = previewSource(new TextEncoder().encode("visible body"));
  const host = previewSurface([previewEntry("a", async () => source.access)]);
  host.enter();
  await host.screen()!.rows[0].props.onClick();
  const row = host.screen()!.rows[0];
  assert.match(host.screen()!.markup, /visible body/);
  host.focus(false);
  assert.ok(!host.screen());
  assert.equal(host.enter(), false);
  host.focus(true);
  assert.ok(!host.screen());
  assert.equal(host.enter(), true);
  await row.props.onClick();
  assert.doesNotMatch(host.screen()!.markup, /visible body/);
  assert.equal(source.opens(), 1);
  await host.screen()!.rows[0].props.onClick();
  assert.equal(source.opens(), 2);
  host.exit();
});

test("preview surface: an internal focus transfer keeps the view; unknown or outside targets withdraw it", async () => {
  for (const outside of [null, new EventTarget()]) {
    const source = previewSource(new TextEncoder().encode("visible body"));
    const host = previewSurface([previewEntry("a", async () => source.access)]);
    host.enter();
    await host.screen()!.rows[0].props.onClick();
    const before = host.paints();
    host.leave(host.inside);
    host.leave(host.panel);
    assert.match(host.screen()!.markup, /visible body/);
    assert.equal(host.paints(), before);
    host.leave(outside);
    assert.ok(!host.screen());
    assert.equal(source.opens(), 1);
    host.exit();
  }
});

test("preview surface: hidden documents reject entry and a delayed previous read cannot replace a new view", async () => {
  const result = Promise.withResolvers<PreviewAccess>();
  const old = previewSource(new TextEncoder().encode("retired"));
  const current = previewSource(new TextEncoder().encode("fresh"));
  const signals: AbortSignal[] = [];
  const host = previewSurface([{
    row: previewRow("same"), acquire(signal) {
      return signals.push(signal) === 1 ? result.promise : Promise.resolve(current.access);
    },
  }]);
  host.enter();
  const pending = host.screen()!.rows[0].props.onClick();
  assert.match(host.screen()!.markup, /正在打开只读预览/);
  host.hide(true);
  assert.ok(!host.screen());
  assert.equal(signals[0].aborted, true);
  assert.equal(host.enter(), false);
  host.hide(false);
  assert.ok(!host.screen());
  host.enter();
  await host.screen()!.rows[0].props.onClick();
  const paints = host.paints();
  result.resolve(old.access);
  await pending;
  assert.equal(host.paints(), paints);
  assert.match(host.screen()!.markup, /fresh/);
  assert.equal(old.opens(), 0);
  assert.equal(current.opens(), 1);
  host.exit();
});

test("preview surface: page exit and explicit disposal clear the paint and remove lifecycle listeners", async () => {
  for (const pageExit of [false, true]) {
    const source = previewSource(new TextEncoder().encode("body on exit"));
    const host = previewSurface([previewEntry("a", async () => source.access)]);
    host.enter();
    await host.screen()!.rows[0].props.onClick();
    const row = host.screen()!.rows[0];
    assert.match(host.screen()!.markup, /body on exit/);
    if (pageExit) host.page.dispatchEvent(new Event("pagehide"));
    else host.exit();
    assert.ok(!host.screen());
    const paints = host.paints();
    host.exit();
    host.focus(true);
    host.hide(false);
    await row.props.onClick();
    assert.equal(host.enter(), false);
    assert.equal(host.paints(), paints);
    assert.equal(source.opens(), 1);
    for (const [target, type] of [[host.page, "focus"], [host.page, "blur"], [host.page, "pagehide"],
      [host.document, "visibilitychange"], [host.panel, "focusout"]] as const) {
      assert.equal(getEventListeners(target, type).length, 0);
    }
  }
});

test("preview surface: losing focus inside receipt verification cannot paint its returned text", async () => {
  const source = previewSource(new TextEncoder().encode("retired during verification"));
  const host = previewSurface([previewEntry("a", async () => ({
    kind: "reader", reader: {
      open: source.access.reader.open,
      editorText(receipt: unknown) {
        host.focus(false);
        return source.access.reader.editorText(receipt);
      },
    },
  }))]);
  host.enter();
  await host.screen()!.rows[0].props.onClick();
  assert.equal(source.opens(), 1);
  assert.ok(!host.screen());
  host.focus(true);
  assert.ok(!host.screen());
  host.exit();
});

test("preview surface: exiting during acquisition prevents re-entry and retirement survives a late reply", async () => {
  const source = previewSource(new TextEncoder().encode("never display"));
  const delayed = Promise.withResolvers<PreviewAccess>();
  let reentered: boolean | undefined;
  const host = previewSurface([{
    row: previewRow("a"), acquire(signal) {
      signal.addEventListener("abort", () => { reentered = host.enter(); });
      return delayed.promise;
    },
  }]);
  host.enter();
  const pending = host.screen()!.rows[0].props.onClick();
  host.exit();
  assert.equal(reentered, false);
  assert.ok(!host.screen());
  const paints = host.paints();
  delayed.resolve(source.access);
  await pending;
  assert.equal(source.opens(), 0);
  assert.equal(host.paints(), paints);
  assert.ok(!host.screen());
});

// Real class, event handlers, and render output. The memory fixture performs
// synchronous state commits and lifecycle calls; it is not a browser renderer.
function mountedPreview(entries: readonly WorkspacePreviewEntry[]) {
  const events = previewSurfaceEvents();
  const component = new SafeWorkspacePreview({ directory: previewDirectory, entries });
  const ref = component.render().props.ref;
  ref.current = events.surface.panel;
  component.setState = (update: object) => { component.state = { ...component.state, ...update }; };
  function render() {
    const tree = component.render();
    const [heading, child] = tree.props.children;
    const toggle = heading.type === "button" ? heading : heading.props.children.find((item: any) => item?.type === "button");
    if (toggle.props.ref) toggle.props.ref.current = events.trigger;
    const controls = child && workspaceControls(child.type(child.props));
    return { toggle, controls, keyboard: tree.props.onKeyDown, markup: renderToStaticMarkup(tree) };
  }
  return {
    ...events, render,
    replace(directory: string, entries: readonly WorkspacePreviewEntry[]) {
      const prior = component.props;
      component.props = { directory, entries };
      const beforeCommit = render();
      component.componentDidUpdate?.(prior);
      return beforeCommit;
    },
    unmount() {
      component.componentWillUnmount();
      ref.current = null;
    },
  };
}

test("safe preview: server rendering is closed, with no directory, row, request or implicit access", () => {
  let requests = 0;
  const entries = [previewEntry("private-name", async () => { requests++; return { kind: "denied" }; })];
  const markup = renderToStaticMarkup(createElement(SafeWorkspacePreview, { directory: previewDirectory, entries }));
  assert.match(markup, /aria-expanded="false"[^>]*>进入只读预览/);
  assert.doesNotMatch(markup, /private-name|workspace-panel|workspace-editor|\/workspace|href=/);
  assert.equal(requests, 0);
});

test("safe preview: entering still requires a file click, internal focus survives, exit drops the pane", async () => {
  const source = previewSource(new TextEncoder().encode("A\ufffdB"));
  const instance = mountedPreview([previewEntry("sample", async () => source.access)]);
  instance.render().toggle.props.onClick();
  const list = instance.render();
  assert.match(list.markup, /aria-expanded="true" aria-controls="workspace-panel"[^>]*>退出只读预览/);
  assert.equal(source.opens(), 0);
  const click = list.controls.rows[0].props.onClick();
  assert.match(instance.render().markup, /正在打开只读预览/);
  await click;
  instance.leave(instance.inside);
  const ready = instance.render();
  assert.match(ready.markup, /A�B<\/textarea>/);
  assert.doesNotMatch(ready.markup, /href=|workspace-save-usage|保存工作区文件/);
  assert.equal(ready.controls.editor.props.readOnly, true);
  assert.equal(ready.controls.editor.props.onChange, undefined);
  ready.toggle.props.onClick();
  assert.doesNotMatch(instance.render().markup, /A�B|sample|workspace-panel/);
  assert.equal(getEventListeners(instance.surface.page, "blur").length, 0);
  await list.controls.rows[0].props.onClick();
  assert.equal(source.opens(), 1);
  assert.equal(source.fixture.stages(), 0);
  instance.unmount();
});

test("safe preview: new directory or entry identity suppresses the old pane even before lifecycle cleanup", async () => {
  for (const switchDirectory of [false, true]) {
    const source = previewSource(new TextEncoder().encode("retired body"));
    const entries = [previewEntry("same", async () => source.access)];
    const instance = mountedPreview(entries);
    instance.render().toggle.props.onClick();
    await instance.render().controls.rows[0].props.onClick();
    const first = instance.render();
    assert.match(first.markup, /retired body/);
    const transition = instance.replace(switchDirectory ? "/other" : previewDirectory,
      switchDirectory ? entries : entries.slice());
    assert.doesNotMatch(transition.markup, /retired body|workspace-panel/);
    assert.equal(getEventListeners(instance.surface.page, "blur").length, 0);
    instance.replace(previewDirectory, entries);
    assert.doesNotMatch(instance.render().markup, /retired body|workspace-panel/);
    await first.controls.rows[0].props.onClick();
    assert.equal(source.opens(), 1);
    instance.unmount();
  }
});

test("safe preview: blur and refocus do not resurrect a frame or re-enable an old toggle", async () => {
  const source = previewSource(new TextEncoder().encode("private text"));
  const instance = mountedPreview([previewEntry("a", async () => source.access)]);
  const old = instance.render().toggle;
  old.props.onClick();
  await instance.render().controls.rows[0].props.onClick();
  instance.focus(false);
  instance.focus(true);
  old.props.onClick();
  assert.doesNotMatch(instance.render().markup, /private text|workspace-panel/);
  instance.render().toggle.props.onClick();
  assert.match(instance.render().markup, /请选择文件/);
  assert.equal(source.opens(), 1);
  instance.hide(true);
  instance.render().toggle.props.onClick();
  assert.doesNotMatch(instance.render().markup, /workspace-panel/);
  assert.equal(getEventListeners(instance.surface.document, "visibilitychange").length, 0);
  instance.unmount();
});

test("safe preview: replacing a source or unmounting disarms a pending reader and retires listeners", async () => {
  for (const unmount of [false, true]) {
    const source = previewSource(new TextEncoder().encode("never open"));
    const delayed = Promise.withResolvers<PreviewAccess>();
    const signals: AbortSignal[] = [];
    const instance = mountedPreview([{
      row: previewRow("same"), acquire(signal) { signals.push(signal); return delayed.promise; },
    }]);
    instance.render().toggle.props.onClick();
    const action = instance.render().controls.rows[0].props.onClick();
    if (unmount) instance.unmount();
    else instance.replace(previewDirectory, []);
    const { page, document, panel } = instance.surface;
    assert.equal(signals[0].aborted, true);
    assert.equal(getEventListeners(page, "pagehide").length, 0);
    assert.equal(getEventListeners(document, "visibilitychange").length, 0);
    assert.equal(getEventListeners(panel, "focusout").length, 0);
    delayed.resolve(source.access);
    await action;
    assert.equal(source.opens(), 0);
    if (!unmount) {
      assert.doesNotMatch(instance.render().markup, /never open|workspace-panel/);
      instance.unmount();
    }
  }
});

function previewKey(instance: ReturnType<typeof mountedPreview>, extra: object = {}) {
  const { panel, document } = instance.surface;
  let prevented = 0;
  let stopped = 0;
  instance.render().keyboard?.({
    key: "Escape", currentTarget: panel, target: document.activeElement,
    nativeEvent: { isComposing: false, keyCode: 27 },
    preventDefault() { prevented++; }, stopPropagation() { stopped++; }, ...extra,
  });
  return [prevented, stopped];
}

test("preview access: Escape exits a focused preview once and returns focus to the stable trigger", async () => {
  const source = previewSource(new TextEncoder().encode("visible text"));
  const instance = mountedPreview([previewEntry("a", async () => source.access)]);
  const { document } = instance.surface;
  document.activeElement = instance.trigger;
  assert.deepEqual(previewKey(instance), [0, 0]);
  instance.render().toggle.props.onClick();
  document.activeElement = instance.inside;
  await instance.render().controls.rows[0].props.onClick();
  assert.deepEqual(instance.focusCalls, []);
  assert.deepEqual(previewKey(instance), [1, 1]);
  assert.equal(document.activeElement, instance.trigger);
  assert.deepEqual(instance.focusCalls, [true]);
  assert.doesNotMatch(instance.render().markup, /visible text|workspace-panel|aria-keyshortcuts/);
  assert.deepEqual(previewKey(instance), [0, 0]);
  instance.render().toggle.props.onClick();
  assert.deepEqual(previewKey(instance), [1, 1]);
  assert.deepEqual(instance.focusCalls, [true]);
  instance.unmount();
});

test("preview access: no global shortcut, composition, modified, repeated, consumed or stale Escape", () => {
  const instance = mountedPreview([]);
  instance.render().toggle.props.onClick();
  instance.surface.document.activeElement = instance.inside;
  for (const extra of [
    { key: "Enter" }, { key: "Tab" }, { altKey: true }, { ctrlKey: true }, { metaKey: true }, { shiftKey: true },
    { repeat: true }, { defaultPrevented: true }, { nativeEvent: { isComposing: true } },
    { nativeEvent: { keyCode: 229 } }, { target: new EventTarget() },
  ]) assert.deepEqual(previewKey(instance, extra), [0, 0]);
  instance.surface.document.activeElement = new EventTarget();
  assert.deepEqual(previewKey(instance), [0, 0]);
  assert.match(instance.render().markup, /退出只读预览/);
  assert.equal(getEventListeners(instance.surface.page, "keydown").length, 0);
  instance.focus(false);
  assert.deepEqual(instance.focusCalls, []);
  assert.doesNotMatch(instance.render().markup, /workspace-panel/);
  instance.unmount();
});

test("preview access: a pending read relinquishing focus during Escape does not take it back", async () => {
  const delayed = Promise.withResolvers<PreviewAccess>();
  const elsewhere = new EventTarget();
  const instance = mountedPreview([{
    row: previewRow("a"), acquire(signal) {
      signal.addEventListener("abort", () => { instance.surface.document.activeElement = elsewhere; });
      return delayed.promise;
    },
  }]);
  instance.render().toggle.props.onClick();
  instance.surface.document.activeElement = instance.inside;
  const pending = instance.render().controls.rows[0].props.onClick();
  assert.deepEqual(previewKey(instance), [1, 1]);
  delayed.resolve({ kind: "denied" });
  await pending;
  assert.equal(instance.surface.document.activeElement, elsewhere);
  assert.deepEqual(instance.focusCalls, []);
  assert.doesNotMatch(instance.render().markup, /workspace-panel|没有读取权限/);
  instance.unmount();
});

test("preview access: a named heading, keyboard hint and atomic note preserve long labels and the empty verdict", async () => {
  const source = previewSource(new Uint8Array());
  const name = " A  B<&" + "文".repeat(72);
  const instance = mountedPreview([previewEntry(name, async () => source.access)]);
  assert.match(instance.render().markup, /<h2[^>]*>工作区只读预览<\/h2>/);
  instance.render().toggle.props.onClick();
  assert.match(instance.render().markup, /aria-keyshortcuts="Escape"/);
  await instance.render().controls.rows[0].props.onClick();
  const { markup } = instance.render();
  assert.match(markup, /id="workspace-preview-note"[^>]*aria-atomic="true"[^>]*role="status"/);
  assert.ok(markup.includes("只读预览： A  B&lt;&amp;" + "文".repeat(72) + "（空文件）。不可编辑、保存或下载。"));
  assert.match(markup, /aria-label="只读预览正文" aria-describedby="workspace-preview-note"/);
  assert.doesNotMatch(markup, /autofocus|aria-modal|role="dialog"/i);
  instance.unmount();
});

test("preview access: narrow icon and path are not anonymous controls, and scoped status rules can wrap", async () => {
  const instance = mountedPreview([previewEntry("a", async () => ({ kind: "denied" }))]);
  instance.render().toggle.props.onClick();
  await instance.render().controls.rows[0].props.onClick();
  const { markup } = instance.render();
  assert.match(markup, /<button[^>]*aria-label="[^"]*预览[^"]*"[^>]*disabled/);
  assert.doesNotMatch(markup, /<button[^>]*class="path-button"|打开对话列表/);
  assert.match(markup, /id="workspace-preview-note"[^>]*aria-atomic="true"[^>]*role="alert"/);
  const css = readFileSync(new URL("../src/components/SafeWorkspacePreview.css", import.meta.url), "utf8");
  const note = css.split(".safe-workspace-preview #workspace-preview-note {")[1].split("}")[0];
  assert.match(note, /white-space:\s*pre-wrap/);
  assert.match(note, /overflow-wrap:\s*anywhere/);
  assert.match(note, /text-overflow:\s*clip/);
  assert.match(css, /\.safe-workspace-preview \.preview-heading\s*\{[^}]*flex-wrap:\s*wrap/);
  assert.match(css, /\.safe-workspace-preview #workspace-editor:focus-visible\s*\{[^}]*outline:/);
  instance.unmount();
});

function recheckButton(view: ReturnType<ReturnType<typeof mountedPreview>["render"]>) {
  const button = view.controls.controls.find((node: any) => node.props.className === "quiet-button");
  assert.ok(button);
  return button.props;
}

test("preview recheck: an explicit check verifies only the displayed receipt, including an empty file", async () => {
  for (const text of ["", "A\ufffdB"]) {
    let requests = 0;
    let checks = 0;
    const source = previewSource(new TextEncoder().encode(text));
    const instance = mountedPreview([previewEntry("a", async () => {
      requests++;
      return { kind: "reader", reader: {
        open: source.access.reader.open,
        editorText(receipt: unknown) { checks++; return source.access.reader.editorText(receipt); },
      } };
    })]);
    instance.render().toggle.props.onClick();
    const idle = instance.render();
    assert.equal(recheckButton(idle).disabled, true);
    const action = idle.controls.rows[0].props.onClick();
    assert.equal(recheckButton(instance.render()).onClick, undefined);
    await action;
    assert.deepEqual([requests, source.opens(), checks], [1, 1, 1]);
    const button = recheckButton(instance.render());
    assert.equal(button["aria-label"], "复核当前只读预览的回执");
    assert.equal(button.disabled, false);
    button.onClick();
    button.onClick(); // the old frame no longer owns the action
    const result = instance.render();
    assert.deepEqual([requests, source.opens(), checks], [1, 1, 2]);
    assert.match(result.markup, /role="status">[^<]*已复核本地回执，未重新读取文件。/);
    assert.equal(result.controls.editor.props.value, text);
    assert.equal(result.controls.editor.props.readOnly, true);
    assert.equal(result.controls.save, undefined);
    assert.equal(source.fixture.stages(), 0);
    assert.deepEqual(instance.focusCalls, []);
    instance.unmount();
  }
});

test("preview recheck: a replaced source clears the old text, never loads the replacement implicitly", async () => {
  let requests = 0;
  const source = previewSource(new TextEncoder().encode("first body"));
  const instance = mountedPreview([previewEntry("a", async () => { requests++; return source.access; })]);
  instance.render().toggle.props.onClick();
  await instance.render().controls.rows[0].props.onClick();
  source.fixture.replace(new TextEncoder().encode("new body"));
  const old = instance.render();
  assert.match(old.markup, /first body/);
  recheckButton(old).onClick();
  const stale = instance.render();
  assert.match(stale.markup, /role="alert">[^<]*读取已失效/);
  assert.doesNotMatch(stale.markup, /first body|new body|已复核本地回执/);
  assert.equal(recheckButton(stale).disabled, true);
  assert.equal(recheckButton(stale).onClick, undefined);
  assert.deepEqual([requests, source.opens()], [1, 1]);
  await stale.controls.rows[0].props.onClick();
  assert.match(instance.render().markup, /new body/);
  assert.deepEqual([requests, source.opens()], [2, 2]);
  assert.equal(source.fixture.stages(), 0);
  instance.unmount();
});

test("preview recheck: old callbacks are inert during another choice, after replacement, and after exit", async () => {
  const delayed = Promise.withResolvers<PreviewAccess>();
  const source = previewSource(new TextEncoder().encode("visible"));
  let checks = 0;
  const access = { kind: "reader" as const, reader: {
    open: source.access.reader.open,
    editorText(receipt: unknown) { checks++; return source.access.reader.editorText(receipt); },
  } };
  const instance = mountedPreview([previewEntry("a", async () => access), previewEntry("b", () => delayed.promise)]);
  instance.render().toggle.props.onClick();
  await instance.render().controls.rows[0].props.onClick();
  const a = instance.render();
  const old = recheckButton(a).onClick;
  const pending = a.controls.rows[1].props.onClick();
  old();
  assert.match(instance.render().markup, /正在打开只读预览/);
  delayed.resolve(access);
  await pending;
  old();
  assert.equal(checks, 2);
  const b = instance.render();
  assert.doesNotMatch(b.markup, /已复核本地回执/);
  b.toggle.props.onClick();
  recheckButton(b).onClick();
  assert.equal(checks, 2);
  assert.doesNotMatch(instance.render().markup, /visible|workspace-panel/);
  instance.unmount();
});

test("preview recheck: a synchronous blur or verification error cannot restore the prior frame", async () => {
  for (const blur of [true, false]) {
    const source = previewSource(new TextEncoder().encode("private body"));
    let checks = 0;
    const instance = mountedPreview([previewEntry("a", async () => ({
      kind: "reader", reader: {
        open: source.access.reader.open,
        editorText(receipt: unknown) {
          if (++checks === 2) {
            if (blur) instance.focus(false);
            else throw new Error("private failure");
          }
          return source.access.reader.editorText(receipt);
        },
      },
    }))]);
    instance.render().toggle.props.onClick();
    await instance.render().controls.rows[0].props.onClick();
    recheckButton(instance.render()).onClick();
    const result = instance.render();
    assert.doesNotMatch(result.markup, /private|已复核本地回执/);
    if (blur) assert.doesNotMatch(result.markup, /workspace-panel/);
    else assert.match(result.markup, /读取已失效/);
    assert.deepEqual([source.opens(), checks], [1, 2]);
    instance.unmount();
  }
});

test("preview recheck: normal directory refresh is unchanged and never a preview fallback", () => {
  let refreshes = 0;
  let rechecks = 0;
  const props = {
    ...readonlyPreview(previewDirectory, []).snapshot().pane,
    onWorkspaceRefresh: () => { refreshes++; }, onWorkspacePreviewRecheck: () => { rechecks++; },
  };
  const button = (extra: object) => {
    const tree = load("./ContextPane").ContextPane({ ...props, ...extra });
    return workspaceControls(tree).controls.find(node => node.props.className === "quiet-button").props;
  };
  button({}).onClick();
  assert.deepEqual([refreshes, rechecks], [1, 0]);
  for (const workspacePreview of [{ caption: "waiting", text: null }, { issue: "blocked" },
    { caption: "missing" }, { caption: "not text", text: {} }, { issue: "blocked", text: "ignored" }]) {
    assert.equal(button({ workspacePreview }).onClick, undefined);
  }
  assert.equal(button({ workspacePreview: { caption: "read only", text: "shown" },
    onWorkspacePreviewRecheck: undefined }).onClick, undefined);
  assert.deepEqual([refreshes, rechecks], [1, 0]);
});

const secondPreviewDirectory = "/workspace/other";
function reviewedFile(parent: string, name: string): PreviewEntry["row"] {
  return load("../workspaceChildren").reviewWorkspaceChildren(parent, [
    { name, path: parent + "/" + name, isDirectory: false },
  ])[0];
}

function assertGroupWithdrawn(instance: ReturnType<typeof mountedPreview>) {
  const display = instance.render();
  assert.equal(display.controls.rows.length, 0);
  assert.equal(display.controls.editor.props.value, "");
  assert.equal(display.controls.editor.props.disabled, true);
  assert.equal(display.controls.save, undefined);
  assert.equal(recheckButton(display).onClick, undefined);
  assert.match(display.markup, /role="alert">[^<]*无法核对当前目录的文件列表/);
  assert.doesNotMatch(display.markup, /当前工作区为空|请选择文件|href=/);
}

test("preview rows: a carried-over group cannot be reopened under another directory, even in a new array", async () => {
  for (const copy of [false, true]) {
    const source = previewSource(new TextEncoder().encode("retired body"));
    let calls = 0;
    const old = ["private-one", "private-two"].map(name =>
      previewEntry(name, async () => { calls++; return source.access; }));
    const instance = mountedPreview(old);
    instance.render().toggle.props.onClick();
    const prior = instance.render();
    await prior.controls.rows[0].props.onClick();
    assert.match(instance.render().markup, /retired body/);
    instance.replace(secondPreviewDirectory, copy ? old.slice() : old);
    instance.render().toggle.props.onClick();
    const rows = instance.render().controls.rows;
    for (const row of rows) if (!row.props.disabled) await row.props.onClick();
    for (const row of prior.controls.rows) await row.props.onClick();
    assert.deepEqual([calls, source.opens(), source.fixture.stages()], [1, 1, 0]);
    assertGroupWithdrawn(instance);
    assert.doesNotMatch(instance.render().markup, /private-one|private-two|retired body/);
    instance.unmount();
  }
});

test("preview rows: mixed or duplicate ready entries block the batch; a coherent B list still needs a click", async () => {
  const source = previewSource(new TextEncoder().encode("B body"));
  let calls = 0;
  const name = " A  B+%2F🙂";
  const valid = {
    row: reviewedFile(secondPreviewDirectory, name),
    acquire: async () => { calls++; return source.access; },
  };
  const old = previewEntry("other", async () => { calls++; return source.access; });
  const instance = mountedPreview([old]);
  for (const entries of [[valid, old], [valid, { ...valid }]]) {
    instance.replace(secondPreviewDirectory, entries);
    instance.render().toggle.props.onClick();
    assertGroupWithdrawn(instance);
  }
  instance.replace(secondPreviewDirectory, [valid]);
  assert.ok(!instance.render().controls);
  instance.render().toggle.props.onClick();
  assert.equal(calls, 0);
  const current = instance.render();
  assert.ok(current.markup.includes("<span>" + name + "</span>"));
  await current.controls.rows[0].props.onClick();
  assert.match(instance.render().markup, /B body/);
  assert.deepEqual([calls, source.opens(), source.fixture.stages()], [1, 1, 0]);
  instance.unmount();
});

test("preview rows: an old waiting result stays retired when B supplies its own same-name reader", async () => {
  const late = Promise.withResolvers<PreviewAccess>();
  const a = previewSource(new TextEncoder().encode("A-old"));
  const b = previewSource(new TextEncoder().encode("B-new"));
  const entries = [previewEntry("same.txt", () => late.promise)];
  const instance = mountedPreview(entries);
  instance.render().toggle.props.onClick();
  const first = instance.render().controls.rows[0].props.onClick();
  instance.replace(secondPreviewDirectory, entries);
  instance.render().toggle.props.onClick();
  assertGroupWithdrawn(instance);
  instance.replace(secondPreviewDirectory, [{
    row: reviewedFile(secondPreviewDirectory, "same.txt"), acquire: async () => b.access,
  }]);
  instance.render().toggle.props.onClick();
  assert.deepEqual([a.opens(), b.opens()], [0, 0]);
  await instance.render().controls.rows[0].props.onClick();
  late.resolve(a.access);
  await first;
  assert.match(instance.render().markup, /B-new/);
  assert.doesNotMatch(instance.render().markup, /A-old/);
  assert.deepEqual([a.opens(), b.opens()], [0, 1]);
  instance.unmount();
});

test("preview rows: checking current correspondence must never promote a previously rejected row", async () => {
  const rejected = load("../workspaceChildren").reviewWorkspaceChildren(secondPreviewDirectory, [previewRow("a")])[0];
  assert.equal(rejected.childStatus, "mismatch");
  const source = previewSource(new TextEncoder().encode("valid sibling"));
  let rejectedCalls = 0;
  const instance = mountedPreview([
    { row: rejected, acquire: async () => { rejectedCalls++; return source.access; } },
    previewEntry("b", async () => source.access),
  ]);
  instance.render().toggle.props.onClick();
  const rows = instance.render().controls.rows;
  assert.equal(rows[0].props.disabled, true);
  await rows[0].props.onClick();
  assert.equal(rejectedCalls, 0);
  await rows[1].props.onClick();
  assert.match(instance.render().markup, /valid sibling/);
  assert.equal(source.opens(), 1);
  instance.unmount();
});

test("preview rows: a missing directory or project root is not a child file source", () => {
  const instance = mountedPreview([]);
  for (const parent of ["", "/workspace"]) {
    instance.replace(parent, [{ row: reviewedFile(parent, "a"), acquire: assert.fail }]);
    instance.render().toggle.props.onClick();
    assertGroupWithdrawn(instance);
  }
  instance.unmount();
});

test("preview NUL: the Dart 41 00 42 counterexample decodes strictly but cannot enter the text pane", async () => {
  const bytes = Uint8Array.of(65, 0, 66);
  const { boundary } = syntheticUtf8File(bytes, limits);
  const receipt = boundary.open();
  assert.equal(receipt.kind, "checked");
  assert.equal(boundary.editorText(receipt), "A\0B"); // valid UTF-8, narrower preview policy
  const source = previewSource(bytes);
  const controller = workspacePreviewController(previewDirectory, [previewEntry("a", async () => source.access)]);
  const initial = controlledPanel(controller);
  await initial.rows[0].props.onClick();
  const denied = controlledPanel(controller);
  assert.equal(denied.kind, "nonText");
  assert.match(denied.markup, /role="alert">只读预览：[^<]*空字符（NUL）/);
  assert.doesNotMatch(denied.markup, /UTF-8|没有读取权限|空文件|\0|A�B/);
  assert.equal("text" in denied.pane.workspacePreview, false);
  assert.equal(denied.editor.props.disabled, true);
  assert.equal(denied.editor.props.value, "");
  assert.equal(denied.pane.workspaceContent, "");
  assert.deepEqual(source.fixture.bytes(), bytes);
  assert.deepEqual([source.opens(), source.fixture.stages()], [1, 0]);
});

test("preview NUL: reject the whole body at every scalar boundary, without truncation or replacement", async () => {
  const chars = [..."\ufeffnonpublic🙂\ufffd"];
  const cases = ["\0", "\0\0", ...Array.from({ length: chars.length + 1 }, (_, i) =>
    [...chars.slice(0, i), "\0", ...chars.slice(i)].join(""))];
  for (const body of cases) {
    const source = previewSource(new TextEncoder().encode(body));
    const instance = mountedPreview([previewEntry("a", async () => source.access)]);
    instance.render().toggle.props.onClick();
    await instance.render().controls.rows[0].props.onClick();
    const denied = instance.render();
    assert.equal(denied.controls.editor.props.value, "");
    assert.equal(denied.controls.editor.props.disabled, true);
    assert.equal(denied.controls.save, undefined);
    assert.equal(recheckButton(denied).onClick, undefined);
    assert.match(denied.markup, /空字符（NUL）/);
    assert.doesNotMatch(denied.markup, /nonpublic|🙂|�|\0|href=|空文件/);
    assert.deepEqual([source.opens(), source.fixture.stages()], [1, 0]);
    instance.unmount();
  }
});

test("preview NUL: a failed recheck withdraws prior text until a new explicit selection", async () => {
  const source = previewSource(new TextEncoder().encode("prior body"));
  let requests = 0, checks = 0;
  const instance = mountedPreview([previewEntry("a", async () => {
    requests++;
    return { kind: "reader", reader: {
      open: source.access.reader.open,
      editorText(receipt: unknown) {
        const verified = source.access.reader.editorText(receipt);
        return ++checks === 2 && verified !== null ? verified + "\0suffix" : verified;
      },
    } };
  })]);
  instance.render().toggle.props.onClick();
  await instance.render().controls.rows[0].props.onClick();
  const prior = instance.render();
  assert.equal(prior.controls.editor.props.value, "prior body");
  recheckButton(prior).onClick();
  const blocked = instance.render();
  assert.equal(blocked.controls.editor.props.value, "");
  assert.match(blocked.markup, /空字符（NUL）/);
  assert.doesNotMatch(blocked.markup, /prior body|suffix|已复核本地回执/);
  assert.equal(recheckButton(blocked).onClick, undefined);
  recheckButton(prior).onClick();
  await prior.controls.rows[0].props.onClick();
  assert.deepEqual([requests, source.opens(), checks], [1, 1, 2]);
  await blocked.controls.rows[0].props.onClick();
  assert.equal(instance.render().controls.editor.props.value, "prior body");
  assert.deepEqual([requests, source.opens(), checks, source.fixture.stages()], [2, 2, 3, 0]);
  instance.unmount();
});

test("preview NUL: the last byte is checked; oversized or malformed sources retain their own errors", async () => {
  const atLimit = new Uint8Array(limits.fileReadBytes).fill(65);
  atLimit[atLimit.length - 1] = 0;
  for (const [bytes, expected] of [
    [new Uint8Array(limits.fileReadBytes + 1), "tooLarge"],
    [Uint8Array.of(0, 0xff), "invalid"], [atLimit, "nonText"],
  ] as const) {
    const source = previewSource(bytes);
    const controller = workspacePreviewController(previewDirectory, [previewEntry("a", async () => source.access)]);
    await controlledPanel(controller).rows[0].props.onClick();
    assert.equal(controller.snapshot()?.kind, expected);
    assert.deepEqual([source.opens(), source.fixture.stages()], [1, 0]);
  }
});

test("preview NUL: empty text, literal escapes, the NUL symbol, BOM and real U+FFFD stay exact", async () => {
  for (const body of ["", "\\0", "\\u0000", "␀", "\ufeffA\ufffd🙂\t\n"]) {
    const source = previewSource(new TextEncoder().encode(body));
    const controller = workspacePreviewController(previewDirectory, [previewEntry("a", async () => source.access)]);
    await controlledPanel(controller).rows[0].props.onClick();
    const result = controlledPanel(controller);
    assert.equal(result.kind, "opened");
    assert.equal(result.editor.props.value, body);
    assert.equal(result.editor.props.disabled, false);
    assert.doesNotMatch(result.markup, /空字符（NUL）|role="alert"/);
    assert.equal(source.fixture.stages(), 0);
  }
});

test("preview NUL: preserve all nonzero Unicode scalars in batches and reject the same batches plus NUL", async () => {
  let scalars = 0;
  for (let start = 0; start < 0x110000; start += 0x800) {
    if (start === 0xd800) continue; // surrogate code units are not scalar values
    const first = Math.max(start, 1);
    const length = start + 0x800 - first;
    const text = String.fromCodePoint(...Array.from({ length }, (_, offset) => first + offset));
    scalars += length;
    for (const [value, expected] of [[text, "opened"], [text + "\0", "nonText"]] as const) {
      const source = previewSource(new TextEncoder().encode(value));
      const controller = workspacePreviewController(previewDirectory, [previewEntry("a", async () => source.access)]);
      const { pane } = controller.snapshot()!;
      await pane.onWorkspaceItem(pane.workspaceItems[0]);
      const result = controller.snapshot()!;
      assert.equal(result.kind, expected);
      assert.equal(result.pane.workspacePreview.text, expected === "opened" ? text : undefined);
      assert.deepEqual([source.opens(), source.fixture.stages()], [1, 0]);
      controller.close();
    }
  }
  assert.equal(scalars, 1_112_063);
});

// Static contracts on the shipped selectors, not browser geometry or computed pixels.
// Node 24: node --experimental-strip-types --test --test-name-pattern='^workspace layout:' tests/taskPanel.test.ts
const workspaceScope = ".app-view > .context-pane";
function workspaceDeclarations(width: number, height: number) {
  // Reuse Vite's pinned parser. Match only the literal width/height and orientation
  // queries here; unsupported media (theme, motion) must not leak into this matrix.
  const postcss = createRequire(nodeRequire.resolve("vite/package.json"))("postcss");
  const css = postcss.parse(readFileSync(new URL("../styles.css", import.meta.url), "utf8"));
  const matches = (part: string) => {
    if (part === "(orientation:landscape)") return width > height;
    if (part === "(orientation:portrait)") return width <= height;
    const range = /^\((min|max)-(width|height):(\d+)px\)$/.exec(part);
    if (!range) return false;
    const value = range[2] === "width" ? width : height;
    return range[1] === "min" ? value >= Number(range[3]) : value <= Number(range[3]);
  };
  const values = new Map<string, string>();
  const key = (selector: string, property: string) => selector.replace(/\s*>\s*/g, ">") + "/" + property;
  css.walkRules((rule: any) => {
    for (let p = rule.parent; p?.type === "atrule"; p = p.parent) {
      if (p.name !== "media" || !p.params.replace(/\s/g, "").split(/(?<=\))and(?=\()/).every(matches)) return;
    }
    rule.walkDecls((decl: any) => {
      for (const selector of rule.selectors) values.set(key(selector, decl.prop),
        decl.value.replace(/\s/g, "").replace(/^0\./, "."));
    });
  });
  return (selector: string, property: string) => values.get(key(selector, property));
}

for (const [width, height] of [
  [320, 740], [640, 1024], [641, 1024], [1100, 1400], [1101, 1400],
  [640, 360], [641, 360], [1100, 560], [1100, 561], [1101, 560], [1280, 800],
]) {
  test("workspace layout: " + width + "x" + height + " preserves readable controls and the correct pane", () => {
    const rule = workspaceDeclarations(width, height);
    const local = (selector: string, key: string) => rule(workspaceScope + " " + selector, key);
    assert.equal(rule(".app-view", "grid-template-columns"), width <= 1100
      ? "minmax(0,1fr)" : "260pxminmax(320px,1fr)minmax(260px,300px)");
    assert.equal(rule(".header-actions span", "display"), width <= 640 ? "none" : undefined);
    assert.equal(local("#workspace-editor", "font-size") ?? rule("#workspace-editor", "font")?.split("/")[0], "1rem");
    assert.equal(local(".header-actions span", "display"), "inline");
    assert.equal(local(".context-header strong", "display"), width <= 1100 ? "none" : undefined);
    assert.equal(local(".context-header", "flex-wrap"), "wrap");
    assert.equal(local(".header-actions", "flex-wrap"), "wrap");
    assert.equal(local(".context-header > div:first-child", "min-width"), "0");
    for (const target of [".path-button", ".header-actions > *", ".mobile-context-header button"]) {
      assert.equal(local(target, "min-height"), "44px");
      assert.equal(local(target, "min-width"), "44px");
    }
    assert.equal(local(".workspace-item", "min-height"), "44px");
    assert.equal(local(".header-actions > *", "font-size"), ".875rem");
    assert.equal(local(".path-button", "font-size"), ".875rem");
    assert.equal(local(".workspace-item span:nth-child(2)", "font-size"), ".9375rem");
    assert.equal(local(".workspace-item small", "font-size"), ".8125rem");
    assert.equal(local("#workspace-panel", "overflow"), "auto");
    assert.equal(local(".workspace-editor-wrap", "overflow"), "auto");
    assert.equal(local(".workspace-editor-wrap", "grid-template-rows"), "autominmax(6rem,1fr)auto");
    const shortWide = width > 640 && width <= 1100 && height <= 560 && width > height;
    assert.equal(local(".workspace-layout", "min-height"), shortWide ? "11rem" : "18rem");
    assert.equal(local(".workspace-layout", "grid-template-columns"),
      shortWide ? "minmax(0,2fr)minmax(0,3fr)" : "minmax(0,1fr)");
    assert.equal(local(".workspace-layout", "grid-template-rows") ?? rule(".workspace-layout", "grid-template-rows"),
      shortWide ? "minmax(0,1fr)" : width <= 640 ? "minmax(120px,35%)minmax(0,1fr)" : "minmax(130px,38%)minmax(0,1fr)");
  });
}

test("workspace layout: the ordinary App owns the directly scoped pane and visible focus targets", () => {
  const app = ts.createSourceFile("App.tsx", readFileSync(new URL("../src/App.tsx", import.meta.url), "utf8"),
    ts.ScriptTarget.ES2022, true, ts.ScriptKind.TSX);
  let count = 0;
  function visit(node: ts.Node) {
    if (ts.isJsxSelfClosingElement(node) && node.tagName.getText(app) === "ContextPane") {
      assert.ok(ts.isJsxElement(node.parent));
      const wrapper = node.parent.openingElement;
      assert.equal(wrapper.tagName.getText(app), "div");
      assert.match(wrapper.attributes.getText(app), /"app-view"/);
      assert.doesNotMatch(node.attributes.getText(app), /workspacePreview/);
      count++;
    }
    ts.forEachChild(node, visit);
  }
  visit(app);
  assert.equal(count, 1);
  const rule = workspaceDeclarations(640, 360);
  for (const target of ["button", "a", "#workspace-editor"]) {
    assert.equal(rule(workspaceScope + " " + target + ":focus-visible", "outline"), "2pxsolidvar(--text)");
  }
});

test("workspace layout: real narrow long names, literal spaces and save warnings can wrap without shortening", () => {
  const name = " 记录  +" + "a".repeat(175) + "🙂%2F.txt";
  const directory = "/workspace/demo/" + "目录".repeat(24);
  const path = directory + "/" + name;
  const markup = renderToStaticMarkup(createElement(load("./ContextPane").ContextPane, {
    workspacePath: directory, workspaceItems: [{ name, path, size: 1024, isDirectory: false, childStatus: "ready" }],
    workspaceFilePath: path, workspaceContent: "draft", workspaceDirty: true, workspaceSaveStatus: "uncertain",
    workspaceWriteUsage: { jsonUtf8Bytes: 60, contentUtf16Units: 5, allowed: true },
  }));
  assert.ok(markup.includes('<aside class="context-pane">'));
  assert.ok(markup.includes("<span>" + name + "</span>"));
  assert.ok(markup.includes("<p>" + path + "</p>"));
  assert.match(markup, /再次保存工作区文件/);
  assert.match(markup, /上次保存结果待确认/);
  assert.doesNotMatch(markup, /只读预览/);
  const rule = workspaceDeclarations(320, 740);
  for (const item of [".path-button", ".workspace-item span:nth-child(2)", ".workspace-editor-wrap p"]) {
    assert.equal(rule(workspaceScope + " " + item, "white-space"), "pre-wrap");
    assert.equal(rule(workspaceScope + " " + item, "overflow-wrap"), "anywhere");
  }
  assert.equal(rule(workspaceScope + " .workspace-editor-wrap p", "overflow"), "auto");
  assert.equal(rule(workspaceScope + " .workspace-file-issue", "font-size"), ".875rem");
  assert.equal(rule(workspaceScope + " .workspace-save-result", "font-size"), ".875rem");
});

// React SSR and CSS declarations only. No simulated speech output, browser layout or focus events.
// node --experimental-strip-types --test --test-name-pattern='^workspace save feedback:' tests/taskPanel.test.ts
function saveReferences(markup: string) {
  const save = markup.match(/<button class="primary-small-button"[^>]*>/)![0];
  const editor = markup.match(/<textarea id="workspace-editor"[^>]*>/)![0];
  const references = (tag: string) => tag.match(/aria-describedby="([^"]+)"/)?.[1].split(" ") ?? [];
  const ids = references(editor);
  assert.deepEqual(references(save), ids);
  assert.equal(ids.length, new Set(ids).size);
  for (const id of ids) assert.equal(markup.split('id="' + id + '"').length, 2, id);
  return { save, editor, ids };
}

test("workspace save feedback: the ordinary editor is named even without counters; no phantom help or focus stealing", () => {
  const clean = saveReferences(renderWorkspace(null));
  assert.match(clean.editor, /aria-label="工作区文件正文"/);
  assert.deepEqual(clean.ids, []);
  const { ContextPane } = load("./ContextPane");
  const onWorkspaceSave = () => assert.fail("rendering must not save");
  const tree = ContextPane({ workspaceItems: [], workspaceFilePath: "/workspace/demo/a",
    workspaceContent: "draft", workspaceDirty: true, onWorkspaceSave,
    workspaceWriteUsage: { allowed: true, jsonUtf8Bytes: 60, contentUtf16Units: 5 } });
  const { save, editor } = workspaceControls(tree);
  assert.equal(save.props.onClick, onWorkspaceSave);
  assert.equal(save.props.disabled, false);
  assert.equal(editor.props.value, "draft");
  assert.doesNotMatch(renderToStaticMarkup(tree), /autofocus|tabindex="[1-9]/i);
});

for (const [state, message, kind, blocked] of [
  ["saving", "正在保存。", "status", true],
  ["saved", "文件已保存。", "status", true],
  ["newer", "上一版已保存，当前修改尚未保存。", "status", false],
  ["uncertain", "上次保存结果待确认。", "alert", false],
] as const) {
  test("workspace save feedback: both controls retain the exact " + state + " receipt, not just counters", () => {
    const html = savePanel(state);
    const { ids, save, editor } = saveReferences(html);
    const result = kind === "status" ? "workspace-save-result" : "workspace-save-uncertain";
    assert.deepEqual(ids, state === "saved" ? [result] : [result, "workspace-save-usage"]);
    const node = html.split('id="' + result + '"')[1].split("</div>")[0];
    assert.ok(node.includes('role="' + kind + '"') && node.includes('aria-atomic="true"'));
    assert.ok(node.includes(message));
    assert.equal(save.includes("disabled"), blocked);
    assert.doesNotMatch(editor, /disabled/);
  });
}

test("workspace save feedback: polite receipt target exists before saving and contains no draft or changing counters", () => {
  for (const html of [renderWorkspace(null), savePanel("idle"), savePanel("uncertain")]) {
    assert.match(html, /<div id="workspace-save-result"[^>]*aria-atomic="true"[^>]*role="status"><\/div>/);
    assert.ok(!saveReferences(html).ids.includes("workspace-save-result"));
  }
});

test("workspace save feedback: target loss takes priority over a receipt; unrelated list errors are not save errors", () => {
  const html = targetPanel({ workspaceProjectContext: { current: "other", source: "demo" },
    workspaceFileIssue: "此前的切换确认已失效。", workspaceListIssue: "列表另有提示。",
    workspaceSaveStatus: "receipt_only" });
  const { ids, save, editor } = saveReferences(html);
  assert.deepEqual(ids, ["workspace-save-target", "workspace-file-issue", "workspace-save-result", "workspace-save-usage"]);
  assert.match(html, /id="workspace-save-target"[^>]*role="alert">[^<]*已暂停保存和下载/);
  assert.match(html, /id="workspace-file-issue"[^>]*role="alert">此前的切换确认已失效。/);
  assert.match(html, /id="workspace-save-result"[^>]*role="status">已收到保存回执/);
  assert.match(save, /disabled/);
  assert.doesNotMatch(editor, /disabled/);
  assert.doesNotMatch(html, /文件已保存|原项目|workspace-save-project/);
});

test("workspace save feedback: long project context follows unresolved receipt, before capacity; no duplicate live counters", () => {
  const name = "目录".repeat(54) + "<项目>";
  const html = targetPanel({ workspaceTargetLost: false, workspaceSaveStatus: "uncertain",
    workspaceProjectContext: { current: name, source: "demo" },
    workspaceWriteUsage: { allowed: false, jsonUtf8Bytes: 8_388_700, contentUtf16Units: 4_194_305, unpairedSurrogateAt: 17 } });
  const { ids, save } = saveReferences(html);
  assert.deepEqual(ids, ["workspace-save-uncertain", "workspace-save-project", "workspace-save-usage"]);
  assert.match(html, /id="workspace-save-project"[^>]*role="status">[^<]*&lt;项目&gt;[^<]*原项目「demo」/);
  assert.match(save, /disabled/);
  const details = html.split('id="workspace-save-usage"')[1].split("</div>")[0];
  assert.match(details, /<strong[^>]*role="status">[^<]*不完整的字符[^<]*请求体和正文均超限[^<]*手动保存。<\/strong><span>请求体/);
  assert.doesNotMatch(details.split("<strong")[0], /aria-live|role="status"/);
  assert.doesNotMatch(html, /<项目>|文件已保存/);
});

test("workspace save feedback: long preflight is a keyboard stop with a named group; no stop on clean or preview", () => {
  const html = renderWorkspace({ allowed: false, jsonUtf8Bytes: null, contentUtf16Units: 8, unpairedSurrogateAt: 1 });
  const group = html.match(/<div class="workspace-save-usage"[^>]*>/)?.[0] ?? "";
  for (const attr of ['role="group"', 'tabindex="0"', 'aria-label="保存前检查"', 'aria-describedby="workspace-save-usage"']) {
    assert.ok(group.includes(attr), attr);
  }
  assert.doesNotMatch(group, /aria-live|autofocus/);
  assert.doesNotMatch(renderWorkspace(null), /保存前检查|workspace-save-usage/);
  const preview = displayedPreview(readonlyPreview(previewDirectory, [])).markup;
  assert.doesNotMatch(preview, /保存前检查|workspace-save-|工作区文件正文/);
});

test("workspace save feedback: wrapped counters keep keyboard scrolling and a visible inset outline across narrow panes", () => {
  for (const [w, h] of [[320, 740], [640, 360], [641, 360], [1100, 560], [1101, 560]]) {
    const read = workspaceDeclarations(w, h);
    assert.equal(read(".workspace-save-usage", "overflow"), "auto");
    assert.equal(read(".workspace-save-usage", "overflow-wrap"), "anywhere");
    assert.equal(read(".workspace-save-usage", "max-height"), "min(22vh,9rem)");
    const focus = workspaceScope + " .workspace-save-usage:focus-visible";
    assert.equal(read(focus, "outline"), "2pxsolidvar(--text)");
    assert.equal(read(focus, "outline-offset"), "-2px");
  }
});

// Exercise the real sidebar's local search and native button callbacks. No browser key dispatch.
// node --experimental-strip-types --test --test-name-pattern='^conversation filter:' tests/taskPanel.test.ts
function localSidebar(conversations: Array<{ id: string; title?: string; summary?: string; lastMessage?: string }>) {
  let query = "";
  const selections: typeof conversations = [];
  const source = readFileSync(new URL("../src/components/ConversationSidebar.tsx", import.meta.url), "utf8");
  const code = ts.transpileModule(source, { fileName: "ConversationSidebar.tsx", compilerOptions: {
    target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS, jsx: ts.JsxEmit.ReactJSX,
  } }).outputText;
  const hooks = { useState: () => [query, (next: string) => { query = next; }], useMemo: (fn: () => unknown) => fn() };
  const exports: any = {};
  runInNewContext(code, { exports, require: (name: string) => name === "react" ? hooks : load(name) });
  function render() {
    const tree = exports.ConversationSidebar({
      conversations, selected: selections.at(-1) ?? null, connectionStatus: "offline",
      onSelect: (item: typeof conversations[number]) => selections.push(item),
      onCreate: () => assert.fail("unexpected create"), onDelete: () => assert.fail("unexpected delete"),
    });
    const controls: any[] = [];
    function visit(node: any) {
      if (Array.isArray(node)) return node.forEach(visit);
      if (!node?.props) return;
      if (node.type === "button" || node.type === "input") controls.push(node);
      visit(node.props.children);
    }
    visit(tree);
    const input = controls.find(c => c.props.type === "search");
    return {
      html: renderToStaticMarkup(tree), rows: controls.filter(c => c.props.className === "conversation-item"),
      clear: controls.find(c => c.props.className === "search-clear"),
      search: (value: string) => input.props.onChange({ target: { value } }),
    };
  }
  return { render, selections };
}

test("conversation filter: displayed fallback titles are searchable, including blank and missing titles", () => {
  const { render, selections } = localSidebar([{ id: "a" }, { id: "b", title: "" },
    { id: "c", title: " \t " }, { id: "d", title: "其他" }]);
  render().search("  新会话 ");
  const result = render();
  assert.equal(result.rows.length, 3);
  assert.equal(result.html.match(/<strong>新会话<\/strong>/g)?.length, 3);
  assert.equal(result.html.match(/aria-label="删除“新会话”"/g)?.length, 3);
  assert.doesNotMatch(result.html, /其他|没有找到/);
  assert.deepEqual(selections, []);
});

test("conversation filter: an empty source does not suggest changing keywords when a query remains", () => {
  const { render } = localSidebar([]);
  render().search("guide");
  assert.match(render().html, /还没有会话/);
  assert.doesNotMatch(render().html, /换个关键词试试|没有找到相关会话/);
});

test("conversation filter: select a same-title row by its native button and expose only that current conversation", () => {
  const rows = [{ id: "a", title: "Build" }, { id: "b", title: "其他" }, { id: "c", title: "Build" }];
  const { render, selections } = localSidebar(rows);
  render().search(" BuILd ");
  const result = render();
  assert.equal(result.rows.length, 2);
  assert.deepEqual(selections, []);
  const button = result.rows[1];
  assert.equal(button.type, "button");
  assert.equal(button.props.type, "button");
  assert.equal(button.props.tabIndex, undefined);
  assert.ok(!button.props.disabled);
  button.props.onClick();
  assert.equal(selections.length, 1);
  assert.equal(selections[0], rows[2]);
  render().clear.props.onClick();
  assert.deepEqual(render().rows.map(row => row.props["aria-current"]), [undefined, undefined, "true"]);
  assert.equal(selections.length, 1);
});

test("conversation filter: optional metadata, no match and a cleared query remain distinct without selecting", () => {
  const { render, selections } = localSidebar([{ id: "a", title: "<A>", summary: "Note" },
    { id: "b", title: "B", lastMessage: "NOTED" }]);
  render().search(" note ");
  assert.equal(render().rows.length, 2);
  render().search("missing");
  assert.match(render().html, /没有找到相关会话/);
  assert.doesNotMatch(render().html, /还没有会话/);
  render().clear.props.onClick();
  assert.equal(render().rows.length, 2);
  assert.match(render().html, /&lt;A&gt;/);
  assert.deepEqual(selections, []);
});

test("conversation drawer: only the open mobile layer owns focus; both real triggers identify its panel", () => {
  const sidebar = renderToStaticMarkup(createElement(load("./ConversationSidebar").ConversationSidebar, {
    conversations: [], selected: null, connectionStatus: "offline", onDrawerKeyDown: () => {},
  }));
  assert.match(sidebar, /<aside[^>]*id="conversation-pane"[^>]*tabindex="-1"/);
  for (const conversationsOpen of [true, false]) {
    const workspace = renderToStaticMarkup(createElement(load("./ContextPane").ContextPane, {
      workspaceItems: [], workspaceContent: "", conversationsOpen,
    }));
    for (const markup of [workspace, render({ conversationsOpen })]) {
      const button = markup.match(/<button[^>]*aria-label="打开对话列表"[^>]*>/)?.[0] ?? "";
      assert.match(button, /aria-controls="conversation-pane"/);
      assert.ok(button.includes('aria-expanded="' + conversationsOpen + '"'));
      assert.equal(/<(aside|section)[^>]* inert=/.test(markup), conversationsOpen);
    }
  }
  const selector = ".app-view:not(.conversations-open) .conversation-pane";
  assert.equal(workspaceDeclarations(1100, 768)(selector, "visibility"), "hidden");
  assert.equal(workspaceDeclarations(1101, 768)(selector, "visibility"), undefined);
});
