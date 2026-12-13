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
