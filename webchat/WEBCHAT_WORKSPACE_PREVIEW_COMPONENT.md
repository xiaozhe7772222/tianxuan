# SafeWorkspacePreview：独立的只读预览组件

[默认导出](src/components/SafeWorkspacePreview.tsx#L93-L154)组合 ContextPane、[#22D 读取接口](WEBCHAT_WORKSPACE_PREVIEW_PORT.md)与 [#22E 生命周期](WEBCHAT_WORKSPACE_PREVIEW_LIFETIME.md)。**未接入 App**。没有真实读取实现、服务、路由或新增授权。

## 输入与操作

在独立界面而不是活动编辑器旁使用。以下为接口示意，不是现有 App 调用：

```tsx
import SafeWorkspacePreview from "./components/SafeWorkspacePreview";
import type { WorkspacePreviewEntry } from "./workspacePreview";

function Standalone(props: { directory: string; entries: readonly WorkspacePreviewEntry[] }) {
  return <SafeWorkspacePreview {...props} />;
}
```

- `directory` 是显示目录。`entries` 是当前目录已经核对的列表行及各自行使只读能力的可信函数，不能直接使用旧服务返回的 JSON。保持输入不可变；条目或授权关联发生变化时传新数组。不要与同一页面的另一个 ContextPane 共用固定控件 ID。
- 服务端静态渲染只显示“进入只读预览”。显式进入才在所属页面绑定生命周期，点击有效文件行才询问读取方。入口与退出复用同一按钮。打开后保留原面板的只读提示和错误，不提供编辑、下载或保存。该独立视图不接实际导航、刷新或聊天操作。
- 组件内移动焦点保留显示，离开、页面失焦、隐藏、退出和卸载都会撤掉当前预览。恢复焦点不会重开。目录值或条目数组身份变化时，渲染阶段先隐藏旧内容，随后释放旧监听器和待处理读取。撤回只是本地操作，不代表宿主已停止。

[事件绑定](src/components/SafeWorkspacePreview.tsx#L19-L84)现在由组件和原 7 项生命周期测试共用。原测试目录只提供[合成事件目标](tests/support/previewHost.ts)，不再保留另一套监听和清理逻辑。

## 验证范围

在原锁依赖的 webchat 目录使用 Node 24.24.0、React 19.2.4、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test --test-name-pattern='^(safe preview|preview surface):' tests/taskPanel.test.ts
node --experimental-strip-types --test tests/taskPanel.test.ts
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --jsx react-jsx --lib ES2022,DOM,DOM.Iterable --skipLibCheck src/App.tsx src/components/SafeWorkspacePreview.tsx tests/support/previewHost.ts
```

[新增组件用例](tests/taskPanel.test.ts#L1285-L1413)初版 2 过 3 失败，暴露切换来源仍显示旧正文、失焦前的按钮回调仍能打开面板、替换来源未撤回等待。修正后组件 5/5，连同既有生命周期用例 12/12，整个面板测试文件 62/62，零跳过，类型检查通过。原 21 个 src 文件逐字节未变，未引用新组件；App 仍只向 ContextPane 传原 17 项属性。默认模式的 36 组静态渲染长度与 SHA-256 仍与 #22B 前一致。

关闭状态由 React 服务端静态渲染验证。交互用例调用实际组件的 render、事件和生命周期方法，用内存目标和同步状态提交检查组件返回的 React 元素及静态 HTML。没有验证真实 DOM 挂载、浏览器焦点顺序、并发调度、设备或 APK，未进行 Vite 构建和资源同步。
