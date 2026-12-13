# 只读预览：显式复核当前回执，不重读文件

[独立预览](WEBCHAT_WORKSPACE_PREVIEW_COMPONENT.md)此前没有复核入口；若读取方在打开后使回执失效，已显示的一帧不会自行得知。现在只在有正文（包括合法空文件）和当前复核回调时启用“复核”。[普通 App 的目录刷新](src/App.tsx#L928)仍走原回调，没有接入预览。

- [面板](src/components/ContextPane.tsx#L129-L138)区分目录刷新与可选的 `onWorkspacePreviewRecheck`。预览等待、拒绝、失效、缺少回调或非字符串正文时不触发任何刷新。没有退回目录 API 的路径。
- [当前视图](src/components/SafeWorkspacePreview.tsx#L47-L72)只重新取一次内存快照，由[原读取方](src/workspacePreview.ts#L93-L108)复核已经签发的对象。只接受当前实例、当前一帧的回调。切换选择、退出、失焦或重入都不能借旧按钮重开。
- 有效时保留只读正文，明确提示“已复核本地回执，未重新读取文件。”原始缓冲区已替换或复核失败时撤下旧正文，不显示替换内容或异常细节。要查看新内容必须重新选择文件。

**这不是远程刷新。** 复核只代表可信读取方当前仍认可本地对象，不判断实际磁盘是否改变，不表示具备持续授权、文件版本比对或后台监测能力。未改宿主或协议。

## 离线复验

在原锁依赖的 webchat 目录，Node 24.24.0、React 19.2.4、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test --test-name-pattern='^(safe preview|preview surface|preview access|preview recheck):' tests/taskPanel.test.ts
node --experimental-strip-types --test tests/taskPanel.test.ts
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --jsx react-jsx --lib ES2022,DOM,DOM.Iterable --skipLibCheck src/App.tsx src/components/SafeWorkspacePreview.tsx tests/support/previewHost.ts
```

[新增 5 项](tests/taskPanel.test.ts#L1531-L1667)在 #22G 的初次对照中 1 过 4 失败；实现后另补空缺字段及非文本输入，收紧到字符串才可复核。最终 5/5，连同进入、退出、焦点和标签共 22/22，面板文件 72/72，类型检查通过。合成成功用例中，获取、打开、复核的次数从 1/1/1 变为 1/1/2；暂存仍为零。App、读取控制器、样式及默认面板 36 组静态渲染摘要均未变。

只验证内存事件、组件方法和静态输出。未使用真实服务、数据、浏览器或设备，未构建 Vite 或 APK。
