# 独立只读预览：焦点、Esc 和窄屏标签

范围是 [SafeWorkspacePreview](src/components/SafeWorkspacePreview.tsx) 及 [ContextPane 的可选预览分支](src/components/ContextPane.tsx#L99-L135)。未把预览接入 App，未更改普通编辑器的请求或权限。

## 已复现的缺口和处理

- #22F 没有 Escape 退出路径。[新处理器](src/components/SafeWorkspacePreview.tsx#L134-L155)只在预览展开、事件未被消费且焦点确实属于该预览时处理一次无修饰键的 Escape。跳过组合输入、229 兼容键码、重复按键、修饰键和过期事件。不注册全局键盘监听，不拦截 Tab。
- 打开、载入、失焦或恢复焦点不会主动聚焦。用户明确按 Esc 时，只有原焦点仍在、文档可见且有焦点、入口仍连接在本面板时才将焦点交还入口，并请求避免滚动。若退出期间焦点已经转到别处，不再抢回。
- 增加真实二级标题、展开时的 Esc 提示和快捷键元数据。预览说明与错误保留 status/alert 并设为整条播报；只读正文仍关联说明。只读目录改成文字，不呈现无效的对话按钮。此步预览刷新尚无实际行为，保留具名禁用按钮，不借用 App 的刷新回调。
- 原 [640px 规则](styles.css#L2203-L2207)隐藏操作文字，图标不提供可访问名称；原[编辑器标题](styles.css#L1948-L1956)单行截断。独立组件导入[局部样式](src/components/SafeWorkspacePreview.css)，标题栏可换行，说明与目录保留空格、允许长词换行，给键盘焦点加轮廓。合成用例核对带空格、标记字符及 72 个汉字的名称，保留末尾的空文件和只读说明。

## 离线验证

原锁依赖，Node 24.24.0、React 19.2.4、TypeScript 5.9.2，在 webchat 目录：

```sh
node --experimental-strip-types --test --test-name-pattern='^(safe preview|preview surface|preview access):' tests/taskPanel.test.ts
node --experimental-strip-types --test tests/taskPanel.test.ts
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --jsx react-jsx --lib ES2022,DOM,DOM.Iterable --skipLibCheck src/App.tsx src/components/SafeWorkspacePreview.tsx tests/support/previewHost.ts
```

[新增 5 项](tests/taskPanel.test.ts#L1430-L1523)在 #22F 组件上 1 过 4 失败，更新后 5/5；组件与生命周期合计 17/17，面板文件 67/67，类型检查通过。PostCSS 8.5.19 解析新样式的 13 个选择器，均限于独立预览。原 styles.css 与 App 不变，默认 36 组静态渲染长度及哈希未变。

这里只检查合成焦点事件、组件方法、静态 HTML 和 CSS 规则。没有验证真实浏览器排版、屏幕阅读器播报、输入法、设备或 APK。未启动 WebChat 或 Vite。
