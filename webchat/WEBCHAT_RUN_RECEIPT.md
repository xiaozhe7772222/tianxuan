# WebChat：POST 未拿到可靠回执时保留任务和草稿

依据 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)、[恢复边界审计](TASK_RECOVERY_CONTRACT.md) 和 [9bd8f95 停止回执修复](WEBCHAT_CANCEL_RECEIPT.md)。仅修改保留的 React 页面。没有新增接口、轮询、自动重试、网络依赖或权限。

## 原有问题和判据

- [原页面发送路径](https://github.com/xiaozhe7772222/tianxuan/blob/9bd8f95/webchat/src/App.tsx#L423-L489) 在 2xx 缺少任务号时用自己提交的任务号补齐；遇到异常则移除本地任务、按编号移除消息、尝试重新读取，甚至可能把消息列表恰好为空的新会话删除。
- [宿主路由](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L307-L336) 先登记任务号、调用[发送网关](../app/src/main/java/top/wkbin/tianxuan/webchat/TianXuanWebChatAgentGateway.kt#L82-L86)，再观察会话、读取会话并写出 200。外围捕获异常统一返回 400。因此，400 也可能发生在转交后；丢回执、空消息列表、非预期响应都不能证明未执行。
- 在这个版本的直连桥中，[请求头超限 431 和正文超限 413](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L161-L182) 在分发前返回，[鉴权](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L252-L256)失败的 [401](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L534-L538) 在进入会话路由前返回。本次只将这三个来自 [HTTP 响应封装](src/api.ts) 的状态视为明确拒绝。普通异常带有同名 `status` 属性不算；该判据不是任意中间代理或其他宿主的通用承诺。

## 界面行为

| 情况 | 本地处理 |
| --- | --- |
| 建会话尚未返回 | 同一个草稿的旧回调也不能并发创建两次。[旧桥生成 UUID](../app/src/main/java/top/wkbin/tianxuan/webchat/TianXuanWebChatAgentGateway.kt#L38-L54)；新建回执的编号只接受 1 到 256 位英数字、下划线或短横线，若附带模式则须吻合。创建结果丢失或不合法时不拼接任务路径、不提交任务、不删会话，保留草稿。不保证宿主没有建出空会话。 |
| 任务提交回执吻合 | 必须精确匹配本次字符串 `taskId`。旧桥还返回 `conversationMode` 和 `conversation`；保留原前端对可选字段的兼容，但若给出则模式和会话编号必须吻合。可选 `turnId` 仅作显示标识，限制为 1 到 256 个 UTF-16 单元，排除首尾空白和控制字符。只确认收到了提交回执，不推断任务成功或结束。 |
| 任务被明确拒绝 | 只在原运行仍为当前对象时撤下本地待发送标记。只按对象身份移除本次临时回显，不能按同名编号删除宿主之后替换的消息。保留正文和附件供修改，不主动查询或再发。 |
| 提交结果不明 | 在该会话保留任务号、首次待确认时间及已有聊天内容，显示“发送结果待确认，请勿重复提交”。返回未确认，调用方不清草稿和附件。不自动请求消息、审批、停止或删除。锁住本会话发送、停止及审批，其他会话不受影响。 |

[页面](src/App.tsx)和[任务存储](src/taskUiState.ts)保护断线、已发停止、终态和不同任务的优先级；同一任务的等待审批提示不能单独核实不确定写入。原有精确匹配的 `completed` / `error` 仍可撤下本地运行，这不是持久状态证明。[面板](src/components/ChatPanel.tsx)仅在调用返回确认时清稿；已有正常回执后的列表刷新、事件驱动的消息替换和用户主动删除流程不在异常清理路径内。

## 离线复核

在 `webchat/` 已有冻结依赖，使用 Node 24.24.0、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

先只把[入口测试](tests/taskEntry.test.ts)和[面板测试](tests/taskPanel.test.ts)放入 9bd8f95 的源码副本。新增 17 项，含 3 项已有正确行为的保护。最终红测基线 109 项中 95 通过、14 失败；修改 4 个生产文件后 109/109 通过，0 失败、0 跳过，工程及合成契约类型检查均通过。测试记录请求路径和方法，覆盖畸形回执、状态分类、丢回执、新建会话、跨会话、同编号消息、停止/审批/下一轮竞态、断线旧回执及页面提示。

真实 App 和 hook 在合成边界运行，错误分类走原 `api.ts` 与模拟 fetch，面板使用 React 服务端渲染；不启动宿主或浏览器，不访问设备。该保护限当前页面内存；刷新后持久恢复、任务级快照、幂等提交及重放仍未实现。此源码步骤不改 Android 资源，需另行构建、同步并逐字节校验。
