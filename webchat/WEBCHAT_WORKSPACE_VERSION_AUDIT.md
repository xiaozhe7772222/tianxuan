# 工作区版本审阅：路径通知、写入回执和读后核验是三件事

**结论：现有 WebChat 接口没有带版本的条件写，也没有写后读回验证。** 一个同路径通知可以提示本次读取或覆盖决定需要重看，但不证明文件已删除、由别人改动或当前版本是什么。以下是[工作区编码保护](WEBCHAT_WORKSPACE_UTF16_ASSETS.md)之后、修正前的离线反例；仅用合成数据，没有真实文件、网络、服务器或 Android 操作。

## 逐层核对

| 层 | 实际行为 | 不能据此推断 |
| --- | --- | --- |
| 旧接口路由 | [WebChatBridgeServer.kt:402–419](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L402-L419)只有列表、GET 文件、PUT 文件和下载。操作异常进入 400 分支；没有版本专用的前置条件检查 | 不把普通 400 或客户端缓存模式等同于版本冲突协议 |
| 列表与读取 | 同文件 [421–462](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L421-L462) 列表给 `path,items[{name,path,isDirectory,size}]`，GET 只返回 `content`。[types.ts:118–120](src/types.ts#L118-L120) 也无版本字段 | 同名、同大小、路径仍可点击不代表同一版本 |
| 写入与通知 | [464–470](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L464-L470) 只读 `path,content`，调用 writeFile，发送 `{saved:true}` 后广播 `workspace_changed`，只含 path。浏览器的 append:false 不构成版本检查 | 没有 writer、预期版本、返回版本、提交 ID 或可重放序号；同一页的写入也能触发通知。两个连接的客户端观察顺序不能作为写者证明 |
| HTTP | [565–578](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L565-L578)、[AndroidHttpServer.kt:318–333](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L318-L333) 写响应类型、跨域和传输头；这条链路没有 ETag / Last-Modified 或 If-Match 校验。[api.ts:16–65](src/api.ts#L16-L65) 未提供文件条件头，也不把返回头交给界面 | 工作区请求未指定 cache 模式，不能据此断言实际命中缓存。仅加 no-store 也不是条件写 |
| 原生两条路径 | [WorkspaceFileService.kt:67–90](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L67-L90) 的 readFile / writeFile 不带打开时的版本，写入允许缺失目标，并有复制覆盖回退。[26–50](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L26-L50) 的 openDocument 属于另一条路径；[WorkspaceTextDocument.kt:86–107](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceTextDocument.kt#L86-L107) 核对登记、规范目标、文件键和旧字节后使用原子移动，对外部并发仍是乐观检查 | 同一个服务内部的串行写入锁不会把早先 GET 与后来的 PUT 变为原子比较交换。不能把原生文档保护算到旧桥 |
| 浏览器 | [App.tsx:40–48](src/App.tsx#L40-L48) 标识一次本地打开和草稿快照，不是宿主版本。[620–685](src/App.tsx#L620-L685) GET 核对请求身份和正文类型；PUT 回执要求严格布尔值且检查本地状态。旧 [711–714](src/App.tsx#L711-L714) 对工作区事件仅刷新当前目录 | 没有自动重读文件；`saved` 表示这一版收到写入回执，不表示现在仍等于磁盘内容。无通知也不保证未变化 |
| 独立 Flutter 预览 | [0.1.5 隔离提供者](https://github.com/xiaozhe7772222/tianxuan/blob/dcd02aa81b62c27e18b6c8481f6bd4b52a484100/tablet_app/lib/fixture_workspace.dart#L80-L140) 为合成目录保留实例内 revision、在途写、旧文对比和暂存替换 | 这不是 WebChat 的 HTTP 版本，也不能映射到真实项目身份 |

旧宿主基线 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)；WebChat 测试前的 App.tsx = `69dbcd3e7552046fef376053fe7210f015a2c7cd742a68780b12e13e2744b175`，tests/taskEntry.test.ts = `600b9ee0e0cae194f4d4480ff9bd9f298cdd2eb49ef6d5a1f9d32a7ecd7ee2e5`，两个文件均按 SHA-256 固定。

## 五项反例和对照

1. **红：迟到的目标读取。** A 有草稿，用户已确认尝试打开 B。B 的 GET 在途时收到精确 B 路径通知，刷新后两项仍在且 B 大小为 8。旧快照 `before01` 与合成新版 `after-02` 等长。旧回复却打开 B，A 的草稿被清掉；2 次文件 GET、1 次切换确认、0 次 PUT。不能从通知断言旧回复一定是旧版本，但此处存在这种合法时序。
2. **红（两项）：首次保存前。** 原文 `original` 与合成新版 `parallel` 都是 8 字节。用户修改草稿后接到精确同路径通知。在等长列表返回之前或之后点击保存，旧客户端均无覆盖确认就发出 `path,content,append` 的 PUT；模拟布尔回执后 dirty=false。仅说明有覆盖风险，不声称已覆盖真实文件。
3. **绿（两项）：** 其他路径通知不阻挡正常选择。本人 PUT 期间同路径通知可能来自本页，只触发目录刷新；文件方法序列为 GET、PUT，没有后续文件 GET。回执本身不携带内容比对结果。

最小防护应分开审查：① 只让接到精确同路径通知的当前在途文件读取失去更新资格，保留编辑器，用户自行再选择。② 覆盖决定前对当前打开的精确路径通知作中性提示与人工确认。两者均不能补上失联、外部未通知写入、同名重绑或确认后至写入间的竞态。真正的条件写需要宿主提供绑定身份的版本和原子检查；提交后的额外 GET 既无法防止先前的覆盖，也不是本步的行动。

## 复跑历史红测

在上面固定的修正前 webchat 目录用 Node 24.24.0 和冻结依赖。以下代码只复制到新建的临时测试副本；不要把预期失败的临时用例并入常规测试集。预期 5 项中 3 项失败、2 项通过、进程非零。当前修正版应运行对应的正向回归。

```sh
set -euo pipefail
audit=$(mktemp -d)
cp -R src tests package.json "$audit/"
ln -s "$PWD/node_modules" "$audit/node_modules"
awk '/^\x60\x60\x60ts$/ {on=1;next} /^\x60\x60\x60$/ {on=0} on' WEBCHAT_WORKSPACE_VERSION_AUDIT.md >> "$audit/tests/taskEntry.test.ts"
(cd "$audit" && node --experimental-strip-types --test --test-name-pattern='^audit version:' tests/taskEntry.test.ts)
```

```ts

const versionRow = { ...childEntry(syntheticPath.slice(demoFolder.length + 1)), size: 8 };
const secondVersion = { ...childEntry("second.txt"), size: 8 };

test("audit version: exact pending-read notification must not let an older GET discard an existing draft", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("keep this draft");
  ui.allowDiscard(true);
  selectFile(ui, otherPath);
  assert.equal(ui.files.length, 2);
  assert.equal(ui.confirmations.length, 1);
  // A synthetic writer changes eight bytes to eight bytes between GET snapshot and delivery.
  const snapshot = "before01", current = "after-02";
  assert.notEqual(snapshot, current);
  assert.equal(Buffer.byteLength(snapshot), Buffer.byteLength(current));
  ui.emit({ path: otherPath }, "workspace_changed");
  await replyListing(ui, demoFolder, [versionRow, secondVersion]);
  ui.files[1].reply.resolve({ content: snapshot });
  await flush();
  const view = pane(ui);
  console.log("pending", JSON.stringify({ oldDraftKept: view.workspaceContent === "keep this draft",
    openedOldSnapshot: view.workspaceContent === snapshot, stillOnFirst: view.workspaceFilePath === syntheticPath,
    dirty: view.workspaceDirty, issue: !!view.workspaceFileIssue, methods: ui.files.map(f => f.method),
    confirmations: ui.confirmations.length }));
  assert.equal(view.workspaceFilePath, syntheticPath);
  assert.equal(view.workspaceContent, "keep this draft");
  assert.equal(view.workspaceDirty, true);
  assert.deepEqual(ui.files.map(file => file.method), ["GET", "GET"]);
});

for (const afterList of [false, true]) {
  test("audit version: avoid an unreviewed first overwrite " + (afterList ? "after" : "before") + " a same-size list refresh", async () => {
    const ui = await editor();
    const snapshot = "original", current = "parallel";
    assert.equal(pane(ui).workspaceContent, snapshot);
    assert.equal(Buffer.byteLength(snapshot), Buffer.byteLength(current));
    assert.notEqual(snapshot, current);
    pane(ui).onWorkspaceContent("my draft");
    ui.allowDiscard(false);
    ui.emit({ path: syntheticPath }, "workspace_changed");
    if (afterList) await replyListing(ui, demoFolder, [versionRow, secondVersion]);
    pane(ui).onWorkspaceSave();
    if (!afterList) await replyListing(ui, demoFolder, [versionRow, secondVersion]);
    const submitted = ui.files.find(file => file.method === "PUT");
    if (submitted) { submitted.reply.resolve({ saved: true }); await flush(); }
    const view = pane(ui);
    console.log("prewrite", JSON.stringify({ afterList, methods: ui.files.map(f => f.method),
      confirmations: ui.confirmations.length, dirty: view.workspaceDirty, status: view.workspaceSaveStatus,
      keys: Object.keys(submitted?.body ?? {}) }));
    assert.equal(submitted, undefined);
    assert.equal(view.workspaceContent, "my draft");
    assert.equal(view.workspaceDirty, true);
  });
}

test("audit version: an event for a different file does not invalidate a matching open", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("approved discard");
  ui.allowDiscard(true);
  selectFile(ui, otherPath);
  ui.emit({ path: demoFolder + "/third.txt" }, "workspace_changed");
  await replyListing(ui, demoFolder, [versionRow, secondVersion]);
  ui.files[1].reply.resolve({ content: "current" });
  await flush();
  assert.equal(pane(ui).workspaceFilePath, otherPath);
  assert.equal(pane(ui).workspaceContent, "current");
  assert.equal(pane(ui).workspaceDirty, false);
  assert.deepEqual(ui.files.map(f => f.method), ["GET", "GET"]);
});

test("audit version: a matching SSE during a local PUT may be our own; the receipt is not a read-back", async () => {
  const ui = await editor();
  pane(ui).onWorkspaceContent("my draft");
  pane(ui).onWorkspaceSave();
  assert.deepEqual(ui.files.map(f => f.method), ["GET", "PUT"]);
  assert.deepEqual(Object.keys(ui.files[1].body ?? {}), ["path", "content", "append"]);
  const before = ui.calls.length;
  ui.emit({ path: syntheticPath }, "workspace_changed");
  await replyListing(ui, demoFolder, [versionRow, secondVersion]);
  ui.files[1].reply.resolve({ saved: true });
  await flush();
  assert.deepEqual(ui.calls.slice(before), ["/workspaces"]);
  assert.deepEqual(ui.files.map(f => f.method), ["GET", "PUT"]);
  assert.equal(pane(ui).workspaceTargetLost, false);
  assert.equal(pane(ui).workspaceSaveStatus, "saved");
  assert.equal(pane(ui).workspaceDirty, false);
  const cache = ui.calls.flatMap((path, i) => path.startsWith("/workspaces") ? [[path, ui.methods[i], ui.cacheModes[i] ?? "default"]] : []);
  console.log("receipt", JSON.stringify({cache, readBackAfterPUT: false, writerIdentified: false}));
});
```
