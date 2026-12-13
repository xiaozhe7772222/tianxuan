# 只读预览模块：由可信读取方复核原回执

[控制器](src/workspacePreview.ts)现在可由独立界面复用。**未接入 App**，没有新入口、请求、权限、服务或写回逻辑。以 [#22C](WEBCHAT_WORKSPACE_PREVIEW_CONTROLLER.md) 的 45 项面板用例为基准，保留 [#22B 的可选参数](WEBCHAT_WORKSPACE_PREVIEW_PROP.md)。旧测试目录不再维护第二套请求逻辑。

## 谁负责判断能否显示

[接口定义](src/workspacePreview.ts#L3-L17)用于同一进程内的可信对象，不能从 HTTP JSON 直接构造权限。合成读取方仍为 [严格 UTF-8 内存模型](WEBCHAT_WORKSPACE_UTF8_CONTRACT.md)。

1. 调用方提供当前目录中已经检查过的行和各自的 `acquire(signal)`。控制器只接受当前视图中有效文件行的原对象。没有基于登记名、目录名或路径推断身份。
2. 只有显式选择才触发获取。拒绝、不支持、读取超限、原文无效各自独立。读取方通过 `open()` 返回原对象回执；`checked` 仅表示可以尝试复核，不是正文或授权。
3. 每次取快照时，原读取方必须用 `editorText(receipt)` 同步复核**那一个对象**，仅对当前有效回执返回文本。伪造的同形对象和其他实例的回执都不能从内存模型取出正文。复核返回空字符串表示合法空文件；返回 null、非字符串或抛错会使本次打开失效。后续渲染不会重新尝试，必须用新视图再次选择。关闭或切换时不带出刚返回的旧正文。
4. `changed()` 通知调用方重新读取 `snapshot()`。非空快照的 `pane` 可用于独立 ContextPane，正文只进只读参数；不覆盖活跃草稿。等待中的 `cancel()` 只撤回本地等待并发出 AbortSignal；如果在打开通知里撤回，不调用获取函数。关闭后快照为 null。

这不是签名或远程鉴权。控制器信任由应用注入的读取实现，无法替代宿主的授权、原始字节校验、回执绑定或撤销机制。不后台轮询、不主动探测文件变化、不保证远端操作停止。旧协议没有因此获得可验证的文件回执。

## 只读文本不接受 NUL

[集成审查](WEBCHAT_WORKSPACE_PREVIEW_INTEGRATION_AUDIT.md)指出，平板 0.1.10 的[单文件选择器](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/lib/src/selected_text_channel.dart#L98-L115)明确拒绝 U+0000。其[合成反例](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/test/preview_text_action_test.dart#L864-L896)为 `41 00 42`。这三个字节是合法 UTF-8；[原解码夹具](tests/contracts/workspaceUtf8.ts#L25-L53)依然能精确读出三字符。**解码成功不等于可做文本预览。**

[控制器](src/workspacePreview.ts#L94-L112)只对当前读取方复核后返回的完整字符串应用这一规则。初次打开或显式复核时只要包含一个 U+0000，就撤下正文并显示不支持文本预览的提示，不截断、不替换、不复用旧回执。内部状态 `nonText` 不增加回执或协议字段。原来超限、无效 UTF-8、拒绝访问及失效回执的处理不变。必须在当前视图重新点击文件才能再次获取。

基于 `bdaae7dc9e44570105c2dde342d766c6c8548c2f` 的 105 个 WebChat 文件，在 webchat 目录使用已有依赖：

```sh
node --experimental-strip-types --test --test-name-pattern='^preview NUL:' tests/taskPanel.test.ts
node --experimental-strip-types --test tests/taskPanel.test.ts
```

- [新增 6 项](tests/taskPanel.test.ts#L1792-L1917)仅叠到修正前源码时 1 过 5 失败，修正后 6/6，面板 83/83。覆盖 NUL 位于首、中、尾、仅 NUL、重复 NUL、恰好 4 MiB 末字节、复核失败后旧回调失效和手动重新选择。空文件、可见符号 ␀、字面转义、BOM 及合法 U+FFFD 保留。
- 其中一项将全部 1,112,063 个非零 Unicode 标量分成 543 组，逐组核对返回值与原文相同；同一批逐组追加 NUL 后均拒绝，无暂存。这里比较的是控制器输出，不代表所有字符在浏览器中有可见字形。
- 按[集成审查的类型检查与九个测试文件命令](WEBCHAT_WORKSPACE_PREVIEW_INTEGRATION_AUDIT.md#固定输入复核)复跑，两轮类型检查通过，九个测试文件 278/278（含面板）。未改 Dart、宿主或普通编辑器；未运行 Dart、Android 资源测试、Vite 或 APK 构建，未连真实工作区或服务。本次只对齐 NUL 文本规则，不认证读取方，也不表示两个入口可以互换。

## 迁移时的离线检查（早期验证副本）

在原锁依赖的 webchat 目录，Node 24.24.0、React 19.2.4、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test --test-name-pattern='^(workspace preview( prop)?|preview controller|preview host):' tests/taskPanel.test.ts
node --experimental-strip-types --test tests/taskPanel.test.ts
node node_modules/typescript/bin/tsc --noEmit --strict --allowImportingTsExtensions --target ES2022 --module ESNext --moduleResolution Bundler --jsx react-jsx --lib ES2022,DOM,DOM.Iterable --skipLibCheck src/App.tsx src/workspacePreview.ts tests/support/workspacePreviewController.ts
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

- [新增 5 项](tests/taskPanel.test.ts#L1015-L1096)均通过。迁移前的合成对照中，复核失败后旧正文可能再次出现，打开通知里撤回也仍会调用获取函数。迁移初版另复现失效前的旧行回调仍可请求，以及复核中关闭仍带回正文；修正后同一组反例均通过。这些是隔离模型的结果，不是线上事故。
- 预览相关 26/26，整个面板文件 50/50，零跳过。[宿主类型适配](tests/contracts/workspacePreview.ts)及[真实面板类型和旧测试适配](tests/support/workspacePreviewController.ts)通过。原 20 个 src 文件逐字节未改，新模块只有一个类型导入，不由这些文件引用。App 仍只向 ContextPane 显式传入原 17 项属性，无预览参数。
- 默认面板的 36 组静态渲染长度与 SHA-256 均与 #22B 之前一致。未跑全项目测试、Vite 构建、Android 资源同步、真实服务或设备。
