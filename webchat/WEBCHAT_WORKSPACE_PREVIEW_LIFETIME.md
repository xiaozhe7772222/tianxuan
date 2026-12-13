# 只读预览：失焦和退出时撤下已呈现的内容

这是[测试专用的内存宿主](tests/support/previewHost.ts)，不接 App。复用 [#22D 控制器](WEBCHAT_WORKSPACE_PREVIEW_PORT.md)、真实 ContextPane 和 [#21B 严格 UTF-8 合成读取](WEBCHAT_WORKSPACE_UTF8_CONTRACT.md)，不新增协议或文件操作。

## 与先前测试的区别

[#22C](WEBCHAT_WORKSPACE_PREVIEW_CONTROLLER.md) 和 #22D 已核对：关闭后控制器快照为空，迟到回执无效。但 `close()` 不通知渲染方。若仅在 `changed()` 时重新读取快照，旧面板仍可能留在宿主保存的上一帧。这里的[合成显示区](tests/taskPanel.test.ts#L1102-L1134)只返回最后一次实际渲染结果，不会在检查时向控制器重新取值。

- 显式进入只显示可选行，点击文件才读取。合法 BOM 和 U+FFFD 均保留；编码了代理单元的无效 UTF-8 不变成可编辑的替换文本。只读预览没有编辑回调、下载链接或保存按钮。
- 面板内转移焦点保留显示。焦点移出、去向不明、页面失焦或文档被隐藏时，立即使旧控制器失效并向显示区提交 null。隐藏或失焦期间不能进入。恢复焦点、重新可见均不自动重开；必须重新进入并选择。
- `pagehide` 或显式退出会永久关闭该宿主实例，同时撤掉五个监听器。退出期间的同步重入、迟到读取及复核回执时失焦都不得让旧内容再次显示。AbortSignal 仍只表示本地放弃等待。

## 离线验证

使用原锁依赖、Node 24.24.0、React 19.2.4、TypeScript 5.9.2，在 webchat 目录执行：

```sh
node --experimental-strip-types --test --test-name-pattern='^preview surface:' tests/taskPanel.test.ts
node --experimental-strip-types --test tests/taskPanel.test.ts
node node_modules/typescript/bin/tsc --noEmit --strict --allowImportingTsExtensions --target ES2022 --module ESNext --moduleResolution Bundler --jsx react-jsx --lib ES2022,DOM,DOM.Iterable --skipLibCheck tests/support/previewHost.ts tests/support/workspacePreviewController.ts
```

[7 项生命周期测试](tests/taskPanel.test.ts#L1136-L1297)在仅响应 changed、退出只调用 close 的临时对照中 1 过 6 失败，绑定后 7/7；整个面板文件 57/57，零跳过。两份测试适配代码的类型检查通过。src 与 #22D 逐字节一致。

事件由内存 EventTarget 合成，面板由 React 静态渲染。撤下显示不等于清除所有内存副本、浏览器历史或截屏。没有运行真实浏览器、宿主服务、工作区、Vite 构建或设备测试。
