# 集成前审查：只读预览必须绑定当前目录和当前读取方

**保持默认关闭。** 这是 [#22H](WEBCHAT_WORKSPACE_PREVIEW_RECHECK.md) 的审查与离线红测，不改变产品。独立组件在目录切换时会撤下旧面板，但调用方若把 A 已审核的条目继续作为 B 的输入，重新进入 B 后的新按钮仍可展示 A 的正文。以下使用合成对象验证，不是对已部署服务或真实权限的结论。

## 最小生产接点与准入条件

| 文件 | 已有职责 | 接入前必须满足 |
| --- | --- | --- |
| [main.tsx](src/main.tsx#L1-L8)、[App.tsx](src/App.tsx#L904-L935) | 入口仅挂载 App。原工作区用 ContextPane，不传只读参数，也没有 SafeWorkspacePreview 入口 | 未获得独立可信的只读能力时不挂载。即使将来可用也要求用户显式进入、再点文件。不得覆盖草稿、复用写回调或在同页挂载冲突的固定控件 ID |
| [App.tsx 的最新列表](src/App.tsx#L339-L379)、[workspaceRoots.ts](src/workspaceRoots.ts#L31-L67)、[workspaceChildren.ts](src/workspaceChildren.ts#L31-L59) | 检查请求代次、返回目录、根登记对应、子项直接归属和重名 | 当前目录、完整审核结果与每行的读取能力必须来自同一份仍有效的列表。目录切换不能只换标题；审核失败不得沿用旧读取方。不可从名称猜路径、修正用户路径或把列表状态当授权 |
| [workspacePreview.ts](src/workspacePreview.ts#L3-L17)、[原回执复核](src/workspacePreview.ts#L93-L108) | 只读接口约束获取、打开和复核。只认原读取方确认的对象，复核失败要求另一次显式选择 | 可信宿主须把授权会话、登记项目、文件身份及本次读取绑定到可撤销的真实回执。对象外形、路径、时间、等长内容均不能替代回执；无效或未知则不显示 |
| [types.ts](src/types.ts#L118-L120)、[api.ts](src/api.ts#L24-L61)、[旧文件读取](src/App.tsx#L624-L646) | 旧文件响应只有可选 content，泛型断言不是验证 | 不能直接把旧 JSON、普通 2xx、写入回执或[路径通知](src/App.tsx#L729-L742)转换为只读能力。当前没有生产回执适配器 |
| 旧 [WebChatBridgeServer.kt:457–462](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L457-L462)、[WorkspaceFileService.kt:67–74](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L67-L74)、[WorkspaceTextDocument.kt:34–41](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceTextDocument.kt#L34-L41) | [既有 v0.46.0 字节证据](WEBCHAT_WORKSPACE_UTF8_READ.md)区分旧桥的宽松读取与另一条严格文档路径 | 必须在持有原字节的一侧执行授权、读取上限和严格解码。无法验证时拒绝或标为不支持。真实 U+FFFD 仍合法；浏览器不能补判原始字节 |
| [SafeWorkspacePreview.tsx](src/components/SafeWorkspacePreview.tsx#L101-L146)、[ContextPane.tsx](src/components/ContextPane.tsx#L111-L192)、[局部样式](src/components/SafeWorkspacePreview.css) | 独立视图、焦点、退出、回执复核与只读展示 | 输入变化、失焦、退出、授权失效必须撤下旧视图。不能靠本地取消声称远端已经停止。保留编辑器、聊天及目录刷新原行为 |
| [verifyAndroidAssets.mjs](scripts/verifyAndroidAssets.mjs)、[Android WebChat 静态入口](WEBCHAT_ANDROID_ASSETS.md) | 旧应用从 app/src/main/assets/webchat 读取资源 | 另行核验实际生产入口、构建产物、资源和目标安装包；仅有源码或组件测试不能说明已进入 APK |

## 既有覆盖和遗漏

- [回执错配与过期](tests/taskPanel.test.ts#L1018-L1098)、[生命周期](tests/taskPanel.test.ts#L1121-L1282)、[显式复核](tests/taskPanel.test.ts#L1531-L1667)均不能证明当前目录和输入行相配。
- [原切换测试](tests/taskPanel.test.ts#L1350-L1369)核对切换时撤下旧正文、旧回调失效；**没有在不同目录重新进入后点击新生成的行**。[控制器选择检查](src/workspacePreview.ts#L35-L60)只核对本次对象、原先的 ready 状态和非目录标记，没有验证该状态是相对于哪一层目录得到的。
- 真实目录的当前授权仍须由宿主判断。客户端可以拒绝明显不相配的输入，但不能由此推断同名目标、同一路径或同一字符串永久对应某个文件。

## 三组内存对照

先在 A 打开 same.txt，切到 B，确认上一帧撤下、旧按钮失效。以下只统计切换后重新进入并点击**新画面中启用的行**产生的增量。两份合成内容均合法，回执均由各自实例核验。没有暂存或保存。

| 给 B 的输入 | 按钮 | A 获取/打开 | B 获取/打开 | B 标题下正文 |
| --- | --- | --- | --- | --- |
| B 审核通过的同名行和 B 读取方 | 可用 | 0/0 | 1/1 | B，符合预期 |
| 把 A 行按 B 重新审核，状态 mismatch | 禁用 | 0/0 | 0/0 | 空，符合预期 |
| 原样沿用已在 A 通过的行和读取方 | 可用 | 1/1 | 0/0 | A，**违反预期** |

此反例是集成方传入了不相配的行与目录，不能推导出当前 App 已有这条入口。后续防护应在获取前核实整组归属，不得将原来已拒绝的行升级为可用；不自动打开、重试、改写路径或另找读取方。

## 复跑修正前的红测

固定 #22H 的源文件 SHA-256：

- src/workspacePreview.ts：`0335538f4edab205c462ef4b49e0b37e3046a49d56b06e54924f249804a7145e`
- src/components/SafeWorkspacePreview.tsx：`097802257106a4cb783beafa1182728535fb4abf604cc1f36f7464c94c932746`
- tests/taskPanel.test.ts：`408c2dc993ed17659c220d66d260a0d3cd4c7abf1fc0b09f889b0f82dfb63bd2`

Node 24.24.0、React 19.2.4、TypeScript 5.9.2。在上述 webchat 目录中使用已有依赖。以下命令只追加到新建的临时副本，不把预期失败并入普通测试。修正前预期 2 过 1 失败，进程退出码 1。

```sh
set -euo pipefail
audit=$(mktemp -d)
cp -R src tests package.json styles.css "$audit/"
ln -s "$PWD/node_modules" "$audit/node_modules"
awk '/^\x60\x60\x60ts$/ {on=1;next} /^\x60\x60\x60$/ {on=0} on' WEBCHAT_WORKSPACE_PREVIEW_INTEGRATION_AUDIT.md >> "$audit/tests/taskPanel.test.ts"
(cd "$audit" && node --experimental-strip-types --test --test-name-pattern='^audit preview directory:' tests/taskPanel.test.ts)
```

```ts

// Only synthetic rows returned by the real reviewer, never fabricated ready flags.
for (const mode of ["matched", "reviewed-again", "carried-over"] as const) {
  test("audit preview directory: " + mode, async () => {
    const { reviewWorkspaceChildren } = load("../workspaceChildren");
    const other = "/workspace/other";
    const [a] = reviewWorkspaceChildren(previewDirectory, [
      { name: "same.txt", path: previewDirectory + "/same.txt", isDirectory: false },
    ]);
    const [b] = reviewWorkspaceChildren(other, [
      { name: "same.txt", path: other + "/same.txt", isDirectory: false },
    ]);
    const [reviewedAgain] = reviewWorkspaceChildren(other, [a]);
    assert.deepEqual([a.childStatus, b.childStatus, reviewedAgain.childStatus], ["ready", "ready", "mismatch"]);
    const first = previewSource(new TextEncoder().encode("BODY_A"));
    const second = previewSource(new TextEncoder().encode("BODY_B"));
    let askA = 0, askB = 0;
    const forA = async () => { askA++; return first.access; };
    const forB = async () => { askB++; return second.access; };
    const initial = [{ row: a, acquire: forA }];
    const instance = mountedPreview(initial);
    try {
      instance.render().toggle.props.onClick();
      const original = instance.render().controls.rows[0];
      await original.props.onClick();
      assert.match(instance.render().markup, /BODY_A/);
      const next = mode === "matched" ? [{ row: b, acquire: forB }]
        : mode === "reviewed-again" ? [{ row: reviewedAgain, acquire: forA }] : initial;
      const transition = instance.replace(other, next);
      assert.doesNotMatch(transition.markup, /BODY_A|workspace-panel/);
      await original.props.onClick();
      assert.deepEqual([askA, first.opens()], [1, 1]);

      instance.render().toggle.props.onClick();
      const reopened = instance.render();
      assert.ok(reopened.markup.includes(other));
      const row = reopened.controls.rows[0];
      const enabled = !!row && !row.props.disabled;
      if (enabled) await row.props.onClick();
      const markup = instance.render().markup;
      const observed = {
        enabled, askA: askA - 1, openA: first.opens() - 1, askB, openB: second.opens(),
        displayA: markup.includes("BODY_A"), displayB: markup.includes("BODY_B"),
        stages: first.fixture.stages() + second.fixture.stages(),
      };
      console.log(mode, JSON.stringify(observed));
      const valid = mode === "matched";
      assert.deepEqual(observed, {
        enabled: valid, askA: 0, openA: 0, askB: Number(valid), openB: Number(valid),
        displayA: false, displayB: valid, stages: 0,
      });
    } finally {
      instance.unmount();
    }
  });
}
```

这里仅运行实际组件方法、内存事件和 React 静态渲染。未改 App、协议或正式测试，未读取用户文件、启动服务、下载资源或制作 APK。
