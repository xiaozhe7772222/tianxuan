# WebChat 断线：保留任务身份，不把重连当作完成

**本次仅修复客户端误报。** 当前页面已知的任务在实时连接中断后进入“状态待确认”，不再保留“正在执行”的停止控件。重新连上只代表传输恢复。若任务在断线期间已经结束且没有后续匹配事件，当前宿主无法向该网页证明它已结束。

## 先核对宿主能提供什么

核对基准为 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 和[此前接入 React 的提交](https://github.com/xiaozhe7772222/tianxuan/commit/a33b362)。路径均相对于 `/webchat/api`。

| 入口或宿主数据 | 实际能确认的内容 | 不能据此判断的内容 |
| --- | --- | --- |
| [GET /events](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L384-L399) 及[广播](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L136-L150) | 建连时发送 ping，后续只向当前连接广播事件名与数据 | 无断线重放、事件序号和任务快照；打开连接不代表任务仍在执行 |
| [GET /conversations](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L486-L493) | 会话 id、title、mode、createdAt、updatedAt、workspace | 不包含 taskId 或任务状态 |
| [GET /conversations/{id}/messages](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L283-L287) | [会话消息](../app/src/main/java/top/wkbin/tianxuan/webchat/TianXuanWebChatAgentGateway.kt#L109-L167)；工具调用和结果各有自己的状态 | 工具卡的 running、success、error 或文本不证明整个任务正在运行、成功或失败 |
| [GET /conversations/{id}/approvals](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L288-L292) | [会话待审批项](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatAgentGateway.kt#L19-L30) | 返回字段没有 taskId；空列表不等于任务结束，有卡片不等于属于当前未知任务 |
| [POST /tasks/{id}/cancel](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L367-L381) | 唯一的任务路由，会移除映射并可能触发取消 | 不能拿写操作探测状态。原版没有任务状态 GET |
| [WebChatSessionSnapshot](../app/src/main/java/top/wkbin/tianxuan/webchat/TianXuanWebChatAgentGateway.kt#L65-L80) | Android 内部按会话汇总 running、waitingApproval、error、messages、approvals | 不是远端可按任务查询的 API。[运行观察器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L338-L365) 用它发送消息及状态变化，不保存可供重放的终态 |

## 客户端怎样处理

1. [实时 hook](src/hooks/useRealtime.ts) 区分初次连接、首次中断和中断后重开。一次断线期间重复错误与重复打开通知不重复触发刷新。中断期间不处理旧事件。
2. [任务存储](src/taskUiState.ts) 在同一次通知中更新所有已知会话，保留 `conversationId`、原始 `taskId` 和第一次失联的本地时间 `unresolvedSince`，将 `renderId` 置空。发送回执中的 `turnId` 不能冒充任务标识。未确认状态只保存在当前页面内存中，不写入磁盘、配对信息或日志。
3. [App](src/App.tsx) 重新连接后，仅为当前已持久化会话分别 GET 消息和待审批列表。[请求层](src/api.ts) 将这两项读取的缓存策略传为 `no-store`。会话切换、较新的消息快照、下一次断线等都会限制迟到结果的适用范围。没有自动执行发送、取消或审批；旧写回执不能重新激活失联任务。新建会话尚未返回时发生断线，不自动发起运行。
4. [聊天面板](src/components/ChatPanel.tsx) 区分连接中断、任务待确认、正在等待审批和正常执行。未确认时可编辑草稿，不能发送、取消或作出审批决定；不播放历史加载卡片的运行中动画。其他已连接且没有已知任务的会话仍可使用。等待审批时也不允许用新发送覆盖已有任务。
5. 只有同一已知会话和任务的有效 `waiting_approval` 事件能把未知状态转回等待审批，再从原接口刷新卡片。匹配的 `completed` 或 `error` 才按原规则撤下该任务状态，不显示成功断言。显式删除会话仍按原删除流程处理。读取失败、超时推测、消息内容和审批列表都不会结束未确认任务。

## 离线验证

使用固定锁文件的已缓存依赖：Linux、Node 24.24.0、pnpm 10.28.0、TypeScript 5.9.2、Vite 7.1.7。独立工作目录中包含此前的 Android 资源和只读核对脚本。

- 原问题复现：发送后模拟断线，宿主终态未送达，重连时原客户端没有发起消息或审批刷新，继续显示旧停止控件。之前的独立审计断言在新代码上通过，不重复计入下列 48 项。
- 在修复前的源码副本只加入新增测试，并限定新用例名称，14 项均失败、无跳过或取消。包括新状态方法或属性在旧版不存在的情况，不是 14 个独立缺陷。
- 修复后全部 **48/48** 通过。新增 14 项为 9 项[入口与请求层](tests/taskEntry.test.ts)、2 项[状态存储](tests/taskUiState.test.ts)和 3 项[聊天面板](tests/taskPanel.test.ts)。入口用合成的 Hook、EventSource 和请求回调；面板用 React DOM 服务端渲染真实组件的静态标记，不是浏览器点击或设备测试。
- `pnpm typecheck` 通过；两次生产构建均转换 42 个模块，3 个产物的路径和字节一致。没有更改依赖或 Android 服务端代码。

从 `webchat/` 目录运行，先确保锁文件对应依赖可离线使用：

```sh
node --experimental-strip-types --test --test-timeout=4000 \
  --test-name-pattern='reconnect:|disconnect:|panel:' \
  tests/taskEntry.test.ts tests/taskUiState.test.ts tests/taskPanel.test.ts
corepack pnpm test
corepack pnpm typecheck
corepack pnpm build
(cd dist && sha256sum index.html assets/*)
```

| 文件 | 字节数 | SHA-256 |
| --- | ---: | --- |
| `index.html` | 742 | `84d79156298fddc03de0767352121878d78ae794b92c9764a2845ffc592951ff` |
| `assets/index-BLwTASnJ.js` | 235617 | `c101181a43999c8b690f7e2c19d0b76f697a6dc60c4cb91f90bc97b0b378fa75` |
| `assets/index-Dv6xYJ81.css` | 33526 | `8cdfe1bac75486b30f174f2c0a66b4e00a57adb41504ee50a55039beefd0f776` |

## 未满足的宿主要求

若要自动恢复**断线期间错过的最终状态**，宿主需要经认证且同时绑定会话、任务的只读快照，或支持去重和顺序检查的重放机制。还应区分未知、执行中、等待审批、取消、失败与已结束，明示过期或服务重启导致的不可确认情况，不能以找不到映射推断成功。此处是后续要求，不代表这些接口已经存在。

没有精确后续事件时，该页面的相关会话将保持待确认，需要在 Android 应用内核对。页面重载后不保留本地任务映射；初次连上前发生的事件也没有重放保证。本次尚未同步新版 Android 静态文件，不属于首个 APK 构建的验收结果。未连接真实服务、模型、浏览器或平板。
