# ContextPane：可选的只读展示，正式入口未启用

基准 `bfaf32017867e98f3d3fe21c4d13fb008f699e6a`（[内存打开模拟](WEBCHAT_WORKSPACE_PREVIEW_MOCK.md)）。这里只给 [ContextPane](src/components/ContextPane.tsx#L23-L25) 增加一个可选参数，并用同一份内存模拟验证。**[App](src/App.tsx#L904-L935) 仍未传入该参数**，现有用户界面没有新增文件入口。

## 从模拟结果到面板

[测试中的映射](tests/taskPanel.test.ts#L720-L737)只用于独立视图，不把它叠加在正在编辑的草稿上：

```ts
const { kind, caption, pane } = session.snapshot();
const workspacePreview = pane.workspaceFileIssue
  ? { issue: pane.workspaceFileIssue }
  : { caption, text: kind === "opened" ? pane.workspaceContent : null };
```

| 传入值 | 实际呈现 |
| --- | --- |
| 省略或 `undefined` | 原编辑器及原有回调；仍由旧逻辑判断能否保存和下载。 |
| `{ caption, text: null }` | 面板内的状态说明提示选择或等待，正文为空且禁用。 |
| `{ caption, text: string }` | [原生只读文本区](src/components/ContextPane.tsx#L158-L175)不禁用，有可访问名称和关联说明，无编辑回调。空串仍是打开成功，区别于尚无内容。 |
| `{ issue }` | 单独的预览错误提示，正文为空且禁用。无权限、无效 UTF-8、不支持和读取过期沿用各自说明，不显示旧文本。 |

显式预览时不创建下载链接或保存按钮，不显示之前的目标高亮、保存回执或容量提示。正文只来自该次预览参数，不回退到编辑器草稿。标题和错误位于面板内，测试不再需要外层说明。

这不是权限或字节校验机制。判断原始字节及当前读取是否仍有效属于[独立模拟边界](WEBCHAT_WORKSPACE_UTF8_CONTRACT.md)。行选择、导航及刷新仍由调用方控制；测试沿用只含内存数据、空写回调和空文件路径的隔离实例。旧服务返回的文本本身不能证明经过严格解码。

## 有限离线复验

在 webchat 目录、原锁依赖下使用 Node 24.24.0、React 与 React DOM 19.2.4、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test --test-name-pattern='^workspace preview( prop)?:' tests/taskPanel.test.ts
node --experimental-strip-types --test tests/taskPanel.test.ts
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --jsx react-jsx --lib ES2022,DOM,DOM.Iterable --skipLibCheck src/App.tsx src/components/ContextPane.tsx
```

- 保持本次测试不变，先使用基准组件：旧模拟 10 项及默认编辑对照 1 项通过，[新增预览的 4 项](tests/taskPanel.test.ts#L768-L837)均失败。替换组件后聚焦 15/15，整个面板测试文件 39/39，零跳过。
- 使用 React 静态渲染并直接检查组件生成的按钮和文本区回调。额外比较未传新参数时的 6 种保存状态 × 2 种目标状态 × 3 类输入（有草稿、无目标、读取错误并且容量未知），36 组 HTML 的长度与逐项 SHA-256 在改动前后均一致。
- 对 App、组件及测试映射的参数赋值做了无输出类型检查。App 源码与基准逐字节相同；TypeScript 语法树只有一处 ContextPane，17 个直接属性，无展开、无预览参数。

这次没有运行整个项目测试、构建 Vite、同步 Android 资源或制作 APK。没有连接服务、读取真实文件或验证设备、浏览器焦点和复制操作。不要把源码变更当成已随安装包交付的功能。
