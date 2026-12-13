# WebChat：按会话和任务筛选实时通知

基线：[天玄 v0.46.0，4fd6a50](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)。
这个检查点只交付 `chat_task_event` 的独立 TypeScript 路由函数和测试，未接入 React 或 APK。
它不修改 Android 授权、会话、网络服务或设备权限。

## 为什么同时核对两个 ID

服务端向已连接的客户端广播事件。[生产端](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L338-L364)
发送任务事件时带上了会话和任务标识。[旧版界面](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/src/App.tsx#L519-L552)
对消息列表核对了所选会话，却直接按任务事件的 `kind` 清空当前运行状态或替换审批列表。
例如，同一会话的上一次运行迟到的结束通知，不应清掉新任务。仅凭会话 ID 无法区分这两次运行。

## 逐字段契约

输入是 EventSource 的事件名和原始 `MessageEvent.data`，以及由调用方独立保留的当前任务标识。
以 [taskEvent() 写出的 JSON](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L503-L513) 为准。

| 输入 | 来源 | 处理 |
| --- | --- | --- |
| 事件名 | SSE event | 只处理 `chat_task_event`。 |
| `conversationId` | Kotlin `sessionId: String` | 与当前会话严格相等，不做数字或字符串转换。 |
| `taskId` | Kotlin `taskId: String` | 与当前运行严格相等，不能用渲染用的 `turnId` 替代。 |
| `kind` | Kotlin 字符串 | `waiting_approval` 提示刷新待审批列表；`completed` 和 `error` 提示重新核对运行结果，保留原始类别。 |
| `approvals` | 可选数组；服务端在列表为空时省略 | 仅允许出现在 `waiting_approval`。不把内容交给 UI，不据此构造批准操作。 |

[WebChatApproval](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatAgentGateway.kt#L19-L30)
的九个字段在此函数中都作为不透明内容丢弃。后续从主机重新取回的审批记录需要单独校验：

| 字段 | Kotlin 类型 | 后续接入时的语义 |
| --- | --- | --- |
| `id` | String | 宿主生成的审批请求标识，需核对会话归属和待决状态。 |
| `toolName` | String | 仅显示工具名，不据此推导可授予的权限。 |
| `argumentsJson` | String | 宿主保留原文并核对摘要；前端不得重排参数后代替原请求。 |
| `workspace` | String | 宿主核对工作区，前端不能自行选择替代目录。 |
| `riskLevel` | String | 风险由宿主判定，未知值不能降级。 |
| `reason` | String | 展示原因，不作为操作指令。 |
| `summary` | String | 展示摘要，不作为可执行内容。 |
| `createdAt` | Long | 毫秒时间戳，超出 JS 安全整数范围时不得精度转换后参与决策。 |
| `expiresAt` | Long | 宿主判断时效；旧记录可使用 `Long.MAX_VALUE`，不能当作 JS 安全整数。 |

本地限制：原文最多 256 KiB（UTF-8），ID 各至多 256 个 UTF-16 码元，非空且无首尾空白、ASCII 控制字符。
拒绝重复或未知的顶层字段。任何不匹配返回 `null`，调用方不得据此清空当前状态。
长度上限是本地策略，非服务端协议保证；超限、断线或协议升级后需通过独立同步恢复。
函数只限制收到的事件文本，无法限制浏览器接收 SSE 数据时已经分配的内存。

## 下一步接入

1. 在发起运行请求前保留 `{conversationId, taskId}`，等待审批期间也要保留。不要从到达的事件反推当前任务。
2. 在 [useRealtime](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/src/hooks/useRealtime.ts#L35-L44) 的通用 JSON 解析前单独处理此事件，从而能拒绝重复字段。
3. `refresh_approvals` 仅提示按会话重新读取待审批记录；`reconcile_run` 仅提示核对当前运行和消息。任务停止不代表执行成功。
4. 异步结果写入界面前，重新调用 `matchesCurrentTask(current, hint)`。同一任务内的多次刷新还要防止旧响应覆盖新响应。
   本函数没有网络请求、去重、顺序号或重放保护，无法判断同一对 ID 下事件的新旧。
5. 服务端仍须验证请求归属、待决状态、运行、参数和时效。这个客户端检查不替代身份认证，也不覆盖其他 SSE 事件、REST 响应或工作流审批。

## 复核

在 `webchat/` 目录执行，测试不需要访问网络或连接设备：

```sh
node --experimental-strip-types --test tests/taskEventGate.test.ts
```

## 此检查点的实际结果

在固定提交的 WebChat 目录副本中只添加上述源文件和测试，使用 Node 24.24.0 与
[锁文件](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/pnpm-lock.yaml)
指定的 TypeScript 5.9.2。编译器下载包的 SHA-512 与锁文件一致，未执行包安装脚本。

```sh
node --experimental-strip-types --test tests/*.test.ts
tsc --noEmit --strict --skipLibCheck --module ESNext --moduleResolution Bundler \
  --target ES2022 --lib ES2022,DOM,DOM.Iterable --isolatedModules src/taskEventGate.ts
```

- 新增路由检查 8 项、已有草稿和快捷短语检查 4 项，共 12 项通过，0 项失败或跳过。
- 新源文件的 TypeScript 严格检查通过。单独运行 `node --check` 不能代替 TypeScript 编译器检查。
- 所有输入均为合成数据。未运行整站类型检查、Vite 构建、APK 构建或真机测试。
- 源文件 SHA-256：`f3ed38f18d1f39411ebf3d9472db8662c51eb82484605827eec15ad0ef941cfd`。
- 测试文件 SHA-256：`de70d972e60c9a58ab0166091afe69fdd357dd796388f1ec02340acbf952acdc`。

完整工程依赖准备好后，再分别执行 `pnpm test`、`pnpm typecheck` 和 `pnpm build`。
只有完成接线、重新打包静态资源并核对 APK 后，才可把此项列为已交付的界面修复。
