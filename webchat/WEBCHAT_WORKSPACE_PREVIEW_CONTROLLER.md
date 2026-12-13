# 只读打开控制器：从内存请求到面板参数

本次只改测试和文档。[控制器](tests/support/workspacePreviewController.ts)复用 [#22A 内存读取](WEBCHAT_WORKSPACE_PREVIEW_MOCK.md)及 [#22B 可选展示](WEBCHAT_WORKSPACE_PREVIEW_PROP.md)，不接 App。验证时 ContextPane 的 SHA-256 为 `f60cb36946f2b92cee2f0e3a8bd4e9e2f2f1e08d29592cda7a1b1c8634972cf3`。没有新按钮、正式宿主接口、权限或安装包。

## 调用与回收

- 用已核验的合成列表行和各自的 `acquire(signal)` 创建独立控制器。创建及读取状态不打开文件。只有当前面板中的有效文件行能发起选择；复制行、目录、不可用条目和旧回调不能取代正在等待的请求。
- 状态改变时调用 `changed()`，由测试调用方重新读取 `snapshot()`。非空快照的 `pane` 可直接传给真实 ContextPane。经过检查的正文只进 `workspacePreview`；编辑正文及旧错误字段留空，文件路径、写入用量保持为空。未授予暂存或保存能力。
- 只在等待期间提供对应请求的 `cancel`。成功撤回后立即回到待选择状态，旧行失效，再向模拟驱动发出 AbortSignal。旧取消回调无权取消后续请求。驱动不响应信号也不能把迟到结果显示出来；**撤回等待不等于宿主已停止，也不保证底层 Promise 已结束**。
- 新选择先让旧操作失效，才通知旧驱动。A→B→A 以最后一次有效选择为准，旧成功及旧异常不再通知视图。`close()` 后快照为 null，不再通知、不自动重启。以上均为本地控制器语义，不是正式 React 挂载或网络协议。

## 复验

在有原锁依赖的 webchat 目录，Node 24.24.0、React 19.2.4、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test --test-name-pattern='^preview controller:' tests/taskPanel.test.ts
node --experimental-strip-types --test tests/taskPanel.test.ts
node node_modules/typescript/bin/tsc --noEmit --strict --allowImportingTsExtensions --target ES2022 --module ESNext --moduleResolution Bundler --jsx react-jsx --lib ES2022,DOM,DOM.Iterable --skipLibCheck tests/support/workspacePreviewController.ts
```

[6 个控制器用例](tests/taskPanel.test.ts#L845-L1012)全部通过，整个面板测试文件 45/45，通过真实组件参数类型检查。合成测试直接调用组件生成的行回调，使用 React 静态渲染核对只读展示。初版仅比较会话及请求，撤销监听器同步重入再加两次旧回调，导致形同一次选择的 A 被请求 4 次。补上[选择代次检查](tests/support/workspacePreviewController.ts#L33-L54)后，同一反例只请求 A 一次，迟到的 A 从未打开，面板保留 B。这是控制器开发中的反例，不是线上事故。

没有对真实数据、后端、浏览器或设备做试验。未进行全项目测试、Vite 构建或资源同步。
