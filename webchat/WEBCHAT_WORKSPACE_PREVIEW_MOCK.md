# 显式只读打开：把内存验证结果投到现有 ContextPane

这是**单独的测试视图**，不是已接线的产品功能。它使用[上一项严格 UTF-8 模拟边界](WEBCHAT_WORKSPACE_UTF8_CONTRACT.md)和实际 [ContextPane](src/components/ContextPane.tsx)，不改 App、组件、宿主、正式协议或权限。所有内容来自合成字节，未打开真实工作区，未启动服务。

## 入口和结果

1. 固定在一份独立的测试目录视图中，把已通过现有子项检查的行与**只读**内存能力绑定。面板只接触行对象，不接收原始字节、写入函数或权限凭据。对象身份必须属于当前列表；同名副本、文件夹、不可用条目和已关闭视图的旧回调都无效。行名不是授权。
2. 挂载、重复渲染、普通刷新和保存入口均不打开文件。只有真实组件[当前文件行的点击回调](src/components/ContextPane.tsx#L136-L146)会为本次选择询问测试驱动。每次选择都重新取得决定，不沿用上次的许可。等待时隐藏上一份正文。
3. 驱动明确提供只读能力后，才调用一次 open。渲染时 editorText 只在内存中复核已签发的读取对象，不重读。迟到的 A→B→A、关闭前的旧结果和失效对象都不能恢复旧正文。重新尝试必须再次选择。

| 结果 | 面板内容 | 不做的事 |
| --- | --- | --- |
| 成功 | 外层 role=status 标明只读、所选名称及不可编辑、保存或下载。已验证文本进原文本区；空串专门标为“空文件” | 不将空串视作失败，不替换 U+FFFD、BOM 或标记文本，不自动打开别的文件 |
| 无权限 | 仅当内存驱动明确拒绝时，原有错误区显示“没有读取权限，未打开文件。”，正文为空 | 不读原始缓冲区，不弹权限申请或尝试其他路径 |
| 原文未通过严格校验 | 原错误区明确指出 UTF-8 校验未通过，不显示有损文本 | 不依据 U+FFFD、文件大小或猜测判定原始字节 |
| 暂不支持 | 缺少可信只读能力或仅收到旧 content、saved、verified 等字段时，显示“当前入口暂不支持经过验证的只读预览。” | 不把未知当作有权限或无权限，不降级到宽松读取 |

超过读取上限、已失效和临时打开失败另有通用说明。所有错误都只用固定文案，不显示异常对象、原始路径或上一份正文。前置合同中的对象身份仅在本实例有效，不能直接序列化为 HTTP 凭据。

## 最小映射和真实限制

[旁路状态投影](tests/contracts/workspacePreview.ts)返回 `snapshot().pane`、`caption` 和 `kind`。测试把 caption 置于面板前的独立状态说明中，失败时使用 [workspaceFileIssue](src/components/ContextPane.tsx#L166)。不把成功渲染为错误。pane 可直接赋给当前组件的参数类型；输入和保存回调都是空操作，投影没有取得 stage 方法。

- 现有组件在 [111–125 行](src/components/ContextPane.tsx#L111-L125)根据文件路径显示下载链接，在 [175–182 行](src/components/ContextPane.tsx#L175-L182)通过路径决定是否启用编辑。因此投影保持 `workspaceFilePath=null`、`workspaceDirty=false`、`workspaceWriteUsage=null`、`workspaceSaveStatus="idle"`，不虚构目标失配。真实保存按钮和文本区均禁用，没有下载链接，即使直接触发合成改写或保存回调也不会暂存。
- 这不是正式的可聚焦、可复制 readOnly 编辑器：原面板仍有“选择文件以查看或编辑”的默认标题，禁用文本框也不等于可聚焦只读控件。状态说明位于测试外层。没有验证浏览器交互、复制、无障碍焦点或设备布局。正式接入前，应另行明确只读标题与控件语义，且与当前编辑器草稿隔离；不得用本投影覆盖正在编辑的页面。
- 不主动监控撤销。关闭或新的选择会使旧结果失效；若模拟宿主更换字节，下一次渲染复核时不再显示旧文本。没有额外订阅或轮询。

## 离线核验

在带冻结依赖和原有 Android 静态夹具的 webchat 目录使用 Node 24.24.0、TypeScript 5.9.2、Vite 7.1.7：

```sh
node --experimental-strip-types --test --test-name-pattern='^workspace preview:' tests/taskPanel.test.ts
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
node node_modules/vite/bin/vite.js build --outDir dist-proof
diff -r dist-proof ../app/src/main/assets/webchat
```

[组件测试](tests/taskPanel.test.ts#L496)聚焦 10/10，全量 239/239，零跳过。直接调用真实组件产生的行按钮回调，使用 React 服务端静态渲染核对文字、错误区、按键、文本和链接。另用以下类型断言在隔离副本通过现有组件签名检查，无需修改其 props：

```ts
import type { ContextPane } from "./src/components/ContextPane";
import type { readonlyPreview } from "./tests/contracts/workspacePreview";

type Projection = ReturnType<ReturnType<typeof readonlyPreview>["snapshot"]>["pane"];
declare const projection: Projection;
const actual: Parameters<typeof ContextPane>[0] = projection;
const unbound: null = projection.workspaceFilePath;
const noPayload: null = projection.workspaceWriteUsage;
const noProject: null = projection.workspaceProjectContext;
```

生产、合同类型检查均通过。Vite 仍转换 46 个模块，产物与[现有静态资源](WEBCHAT_WORKSPACE_NOTICE_ASSETS.md)逐字节一致，合成 ZIP 也匹配。没有新 APK 或实机结论。
