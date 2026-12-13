# WebChat：只用明确回执确认本次保存

依据 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)、[e416b6c 容量预检](WEBCHAT_WORKSPACE_BUDGET_ASSETS.md) 与[本地编辑修订保护](WEBCHAT_WORKSPACE_READS.md)。此步只修改现有工作区编辑器的 PUT 流程和回执反馈。

## 为什么不能收到 2xx 就清除草稿标记

- [原保存回调](https://github.com/xiaozhe7772222/tianxuan/blob/e416b6c/webchat/src/App.tsx#L548-L560)不读取成功响应的字段，也没有在第二次点击前同步锁定。合成反例包含 `{saved:false}`、`{}`、null 仍让草稿变干净，旧回调连点发两个 PUT，以及提交 v1 后编辑为 v2 却被 v1 回执清掉未保存标记。此前的读取保护已经引入本地修订并挡住过期回调，但尚未判定成功响应或并发请求。
- [宿主写入顺序](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L464-L469)是先调用文件服务，再返回 `{"saved":true}`，之后才广播 `workspace_changed`。外层[异常处理](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L402-L417)可能返回 400。没有可信回执不能证明文件未写，也不能据此自动重发。目录事件不是这次保存的回执。

## 本地状态与手动决定

| 状态 | [页面回调](src/App.tsx)与[编辑器](src/components/ContextPane.tsx)行为 |
| --- | --- |
| `idle` | 没有待处理回执。只有当前文件的当前未保存修订，且[容量预检](src/workspaceWrite.ts)通过，才允许发起 PUT。 |
| `saving` | 发请求前同步锁定，重复点击和重绘前捕获的旧回调都不能并发保存或切换文件。可继续编辑和浏览目录，不自动排队下一次写入。 |
| `saved` | 仅当响应的 `saved` 是布尔 true 且仍为同一修订，才撤销未保存标记并在工作区显示“文件已保存”。再编辑时撤下该提示。 |
| `newer` | 回执是布尔 true，但用户已继续编辑。显示“上一版已保存，当前修改尚未保存”，不清新稿。即使先改成别的内容又改回相同文本，也以修订身份区分。 |
| `uncertain` | 包括 false、缺字段、错误类型、空响应及请求异常。只表示没有可靠的肯定回执，不暗示已写入或肯定没写入。保留正文与未保存标记，提示先核对；后续编辑也保留此提示。再次点击保存须明确确认覆盖，拒绝时不发请求。成功打开另一个版本才重置该文件的提示，切换失败不重置。 |

仍只提交原有 `{path, content, append:false}`，不读额外文件、不加状态查询、不自动重试或触发下载。保存结果在工作区内显示，而不是依赖其他页面的错误条或短时弹窗。用户在待确认状态下明确选择放弃草稿和打开文件，仍按前一步的切换提示执行。

**边界：** 这是本页的在途防重和修订判断，不是持久幂等、跨标签锁、条件写入或磁盘版本校验。确认再次保存可能覆盖其他端的修改。未回执的请求保持在途，未新增超时器；刷新后不恢复本地状态。真实宿主是否写入仍需另行核对。

## 离线复核

在已安装冻结依赖的 `webchat/` 中使用 Node 24.24.0、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

先将[入口测试](tests/taskEntry.test.ts)和[静态面板测试](tests/taskPanel.test.ts)放在读取修复后的原生产代码上。新增 8 项，其中 1 项已通过，证明旧回调不能越过新稿容量限制。红测基线 130/137，7 失败；更新后 137/137 通过，0 失败、0 跳过，工程和契约类型检查通过。覆盖快速连点、保存中切换、回执字段类型、断网异常、先后修订、改回同内容、超限新稿、再次覆盖的确认和拒绝、切换失败以及工作区可见提示。

所有请求、文件内容、确认框均为合成测试，未接触用户文件、实际设备或服务。通用 API、原有容量计算和 Android 资源未改。内置资源另步同步验证。
