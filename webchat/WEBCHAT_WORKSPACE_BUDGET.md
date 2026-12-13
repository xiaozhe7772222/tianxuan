# WebChat：保存前分别检查请求字节和文件正文

基于 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 和 [cf7ceda 页面](WEBCHAT_NATIVE_CHECK_ASSETS.md)。沿用[工作区容量对照](WORKSPACE_BOUNDARY_FIXTURES.md)，只对已有的 `PUT /webchat/api/workspaces/file` 增加本地反馈和发送前拦截。

## 两个上限不能换算

| 判据 | 真实输入与范围 | 来源 |
| --- | --- | --- |
| HTTP 请求体 | 对整个 `{ path, content, append: false }` 执行 `JSON.stringify`，再计算 UTF-8 字节，允许 **≤ 2,097,152**（2 MiB）。字段名、引号、路径、转义、布尔值均计入；不是正文长度、文件大小、HTTP 头或 GET 查询串。 | [页面原有 PUT](https://github.com/xiaozhe7772222/tianxuan/blob/cf7ceda/webchat/src/App.tsx#L543-L554)、[实际序列化](src/api.ts#L35-L45)、[Content-Length 判定](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L177-L182)和[上限](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L253-L258) |
| 文件正文 | 只对 `content` 计算 UTF-16 单元数，允许 **≤ 4,194,304**。JavaScript 字符串长度与该处 Kotlin `content.length` 使用相同单位。不是 UTF-8 字节、码点数或屏幕可见字符数。 | [写入路由](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L464-L469)、[文件服务](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L76-L89)和[独立读写上限](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L951-L952) |

HTTP 是前置门槛。即使正文未触碰文件服务上限，含中文、emoji、换行或引号的请求也可能先超过 2 MiB。反之，达到文件服务上限的正文不可能靠较大的原生数字绕过 HTTP。没有按平均字节数估算，也没有用四舍五入后的 MB 显示做决定。

## 使用方式

- 已有文件发生编辑后，[页面](src/App.tsx)按路径、正文和未保存状态复用[本地预检](src/workspaceWrite.ts)。使用现有编辑器数据，不读文件、剪贴板或令牌，不另查路径。测量用的同一对象交给现有请求函数，不改变字段和值。
- [工作区编辑器](src/components/ContextPane.tsx)分别列出请求体已用/上限字节、正文已用/上限 UTF-16 单元，超额时显示准确超出字节数。按钮及文本框关联说明；手机布局隐藏按钮文字时仍有保存按钮的无障碍名称。
- 超限或无法计量时，禁用保存，回调也拦截本次提交。不删减内容、不清未保存标记、不发 PUT。缩短至合规范围后只恢复按钮，不自动保存。这里的草稿留在页面编辑器内，不是写入设备或跨刷新持久化。
- 不修改通用 API、聊天或附件提交、GET、下载、终端、HTTP 头限制、工作区身份和宿主权限。额度内不代表文件可写；该检查不验证响应真假、不解决多个在途读写、版本冲突或防重问题。

## 离线复核

原锁定依赖，Node 24.24.0、TypeScript 5.9.2，在 `webchat/` 中运行：

```sh
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

先在 cf7ceda 原生产源码上只替换[入口合成测试](tests/taskEntry.test.ts)和[React 静态渲染测试](tests/taskPanel.test.ts)，120 项中原有 113 项通过，新增 7 项全部失败。修改后 120/120 通过，0 失败、0 跳过，工程和契约类型检查通过。测试覆盖：

1. 完整 JSON 正负 1 字节及等于上限，超出 1 字节不会发请求，缩短后仍需手动保存。
2. 合成路径带中文、引号和 emoji。空正文、中文、emoji、反斜杠、换行、制表符、空字符和孤立代理项均与[独立夹具](tests/contracts/workspaceBoundary.ts)比较；对允许提交的样例再以真实 `api.ts` 和模拟 fetch 核对完整原始正文及编码字节。
3. 多字节和转义放大、4,194,304 个 UTF-16 单元前后及边界、编码器不可用、未保存内容保持、不阻断另一条聊天的正常发送。
4. 页面显示精确单位、超额数值和不可计量原因；保存被禁用时编辑器仍可修改。

测试只使用合成输入和模拟传输。此步未构建真实 APK、未连接设备或服务，Android 资源另步同步和校验。
