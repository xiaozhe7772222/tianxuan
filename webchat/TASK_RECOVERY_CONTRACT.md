# WebChat 断线恢复：会话事件不能证明持久任务结果

**本次不修后端，不改页面。** [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 的网页任务号只在桥的内存表中关联会话。Harness 另建持久任务号，旧事件没有提供两者之间的持久绑定。即使网页收到与会话和网页任务号完全匹配的 `completed`，也不能据此判定持久任务完成，更不能断言工具成功。重连、会话列表、取消回执同样不能代替任务快照。

对照 [0ae073c 内置页面](WEBCHAT_RECONNECT_ASSETS.md)、[断线处理](WEBCHAT_RECONNECT.md) 和 [3747724 容量夹具](WORKSPACE_BOUNDARY_FIXTURES.md)。本次只增加[纯 TS 对照模型](tests/contracts/taskRecovery.ts)、[合成测试](tests/taskRecovery.test.ts)和本记录。前半对照原版，后半是**未实现的读协议草案**，不是可调用的 API。没有运行 Android 服务、客体 Shell、模型或外部工具。

## 1. 追踪一次请求的身份

| 环节 | 源码事实 | 不能据此推出 |
| --- | --- | --- |
| 浏览器发起 | [App:59–62、403–446](src/App.tsx#L403-L446) 生成网页 `taskId`，关联 `conversation.id`，提交 `taskId / userMessage / userMessageCreatedAt / conversationMode / attachments`。渲染使用的 `turnId` 不参与任务路由 | 网页生成的 ID 不是持久任务主键 |
| 桥收单 | [WebChatBridgeServer:318–336](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L318-L336) 取非空网页 ID 或时间回退值，先写 `taskSessions[taskId] = sessionId`，再调用 `send`、附加观察器，回 `taskId / conversationMode / conversation` | 内存映射不等于数据库提交。这里未见对重发的持久去重；同一键再次写入可替换目标。调用抛错时此段没有回滚该键 |
| 网关转交 | [WebChatAgentGateway:8–17](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatAgentGateway.kt#L8-L17) 和 [TianXuanWebChatAgentGateway:82–95](../app/src/main/java/top/wkbin/tianxuan/webchat/TianXuanWebChatAgentGateway.kt#L82-L95) 的 `send` 只转交会话、文本、图像列表，不接收网页任务号，也不返回持久任务号 | 无法按两个 ID 名称相似建立绑定 |
| 持久化与排队 | [HarnessLoop:566–577](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L566-L577) 为 [PendingMessage](../harness/src/main/java/top/wkbin/tianxuan/harness/PendingMessage.kt#L7-L13) 另生任务号。其 [917–955](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L917-L955) 在协程中创建任务、检查会话、决定直接启动或排队；[847–903](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L847-L903) 分别处理队列、占位和运行声明 | 同一会话可能已有运行者和排队者；取“最新一条”“第一个活跃任务”或按消息时间猜测都不可靠 |
| 操作与恢复 | [HarnessLoop:1147–1152](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L1147-L1152) 另有消息和操作 ID；[385–520](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L385-L520) 的进程恢复还检查授权、预算、关联操作、审批和复核要求 | WebChat 重连不是进程恢复，更没有授权客户端代为重跑 |

**额外收单反例。** 页面[允许只附图不输入文本](src/components/ChatPanel.tsx#L299-L303)，桥 321–325 接受存在图像 data URL 的空文本，HarnessLoop 566–574 也允许图片单独进入。随后 [991–999](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L991-L999) 使用 `pending.text` 做持久任务的 `description`，而 [AgentStateMachine:27–28](../harness/src/main/java/top/wkbin/tianxuan/harness/task/AgentStateMachine.kt#L27-L28) 要求非空白。合成测试只对比两个输入条件，不声称已复现安卓故障或必然返回某个 HTTP 码。

## 2. 宿主实际发了什么

[具体网关:59–80](../app/src/main/java/top/wkbin/tianxuan/webchat/TianXuanWebChatAgentGateway.kt#L59-L80) 合并会话消息、会话运行态、会话状态文案、待审批列表。内部 [WebChatSessionSnapshot](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatAgentGateway.kt#L44-L50) 的五个字段是 `messages / running / waitingApproval / approvals / error`。它没有任务主键、序号或操作归属；也没有作为任务查询结果提供给网页。

| 入口或事件 | 传递的内容与边界 |
| --- | --- |
| [初次连接与重连](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L384-L399) | 通过认证后发 `ping {}`，有连接时还发[心跳](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L103-L110)。[广播:136–149](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L136-L149)只写当前连接的 `event` 和 `data`，没有事件 ID、断点重放、补发任务状态或顺序保证。服务[停止](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L119-L133)会清观察器和映射，不表示持久任务已终止 |
| [会话变更](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L265-L282) | `conversation_created / conversation_deleted` 仅含 `conversationId`。网页还[监听](src/hooks/useRealtime.ts#L9-L16) `conversation_updated`，未在本版 Kotlin 广播调用中找到同名发送点。工作区[另发](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L464-L469) `workspace_changed {path}` |
| [会话、消息与审批 GET](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L260-L292) | 会话是 `id / title / mode / createdAt / updatedAt / workspace`。消息是 `id / user / type / content / createAt / reasoningContent? / isError / isLoading`；[内容映射](../app/src/main/java/top/wkbin/tianxuan/webchat/TianXuanWebChatAgentGateway.kt#L109-L211)区分用户、助手、工具调用、工具结果、能力事件、技能建议、模型切换。单张卡片状态不是任务结果。[审批项](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatAgentGateway.kt#L19-L30)是 `id / toolName / argumentsJson / workspace / riskLevel / reason / summary / createdAt / expiresAt`，没有任务 ID，空列表也不表示已结束 |
| [运行观察器:338–365](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L338-L365) | 新观察器替换**同会话**旧观察器。每帧先发 `messages_replaced {conversationId, conversationMode:"normal", messages}`。再按下表选择任务提示；[信封:503–513](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L503-L513)为 `taskId / kind / conversationId`，仅非空等待列表另带 `approvals`。任务号来自观察器闭包，不来自持久状态记录 |
| [审批 POST](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L293-L305) | 回 `accepted:true`，可选 `taskId` 来自该会话的首个映射。网关核对请求后交给 [异步审批处理](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L1473-L1525)，后续还有[所有权与认领检查](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L958-L989)。不能据回执断言执行成功或自动再次批准 |
| [任务路由:367–381](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L367-L381) | 只有取消 POST，没有状态 GET。先移除映射，命中后调用 `cancel(sessionId)`。200 中的 `cancelled` 表示有无映射，不是目标持久任务已停止的确认。[HarnessLoop:742–792](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L742-L792) 异步按会话处理队列、当前作业与待审批项。不得用取消探测状态；本草案不改该行为，也没有新增按任务取消 |

### 同一事件名为何不能作为持久真相

下表以观察器实际收到的会话帧为条件，**不是**对协程交付时序的预测。[会话枚举](../core/model/src/main/java/top/wkbin/tianxuan/core/model/SessionRunState.kt)只有 5 值，某个会话键也可能缺失。网关在 FAILED 时取的是 `sessionStatuses[sessionId]`，不是 [SessionStateMirrors 中独立的错误流](../harness/src/main/java/top/wkbin/tianxuan/harness/projection/SessionStateMirrors.kt#L65-L91)；[运行收尾](../harness/src/main/java/top/wkbin/tianxuan/harness/projection/SessionStateMirrors.kt#L122-L133)可以清除状态文案。

| 输入帧与历史 | 旧观察器的任务提示 |
| --- | --- |
| RUNNING | 记住“见过运行”，重置等待提示去重位；无运行提示 |
| WAITING_APPROVAL | 不要求曾见 RUNNING；在下次 RUNNING 前只发一次 `waiting_approval`。第一次若审批数组尚空则省略它，之后列表变化本身不补这条提示 |
| 未见 RUNNING，就收到非等待的静止帧 | 不产生终态提示。快速结束、晚附加观察器时不能靠等待下一条事件确认 |
| 见过 RUNNING，随后 FAILED 且状态文案非空 | `error`，移除网页映射并结束该观察器 |
| 见过 RUNNING，随后 COMPLETED、IDLE、缺键或 FAILED 但状态文案为空缺 | 都可能是 `completed`，也会移除映射并结束观察器。[取消路径](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L1054-L1126)和[审批过期](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L281-L293)均可回到 IDLE |

另一反例：两个不同网页任务共用同一会话，新观察器可能仍看到旧任务的会话帧。把同一段 RUNNING → COMPLETED 帧分别交给两个观察器，输出只随闭包的网页任务号改名。**这是归属信息缺失的证明，不是声称实机一定发生了串单。**

## 3. 现有浏览器保护与缺口

- [实时 hook](src/hooks/useRealtime.ts#L36-L62) 中断时屏蔽事件，重连后 [App:582–596](src/App.tsx#L582-L596) 只刷新当前会话的消息和审批。未确认时保留首次断线时间，隐藏执行控件，限制提交和审批。页面重载不会恢复此内存映射。
- 本次直接导入保留的 [routeTaskEvent](src/taskEventGate.ts) 和 [TaskUiState](src/taskUiState.ts#L31-L71) 做对照。模拟重新可接收事件后，精确匹配的旧 `completed` 会撤下失联运行，`waiting_approval` 会清除失联时间并转为等待。前者不显示“工具成功”，但本地记录已被移除。**这是现状，不是下文的目标策略。**
- 另两项是源码分支分析，不是 UI 实机测试：[App:495–500](src/App.tsx#L495-L500) 在取消请求成功返回后直接尝试清除原运行，没有读取 `cancelled` 布尔值；[App:447–482](src/App.tsx#L447-L482) 若 POST 抛错且原运行对象尚未因断线或其他事件替换，可清除本地记录，新建会话的消息列表为空时还可能进入删除分支。丢失回执不等于请求未被受理，空消息列表也不能证明可安全删除或重发。

## 4. 建议的只读快照契约，尚未接线

[持久任务实体](../core/database/src/main/java/top/wkbin/tianxuan/core/database/task/AgentTaskEntity.kt#L17-L57) 的 19 个字段按用途区分：身份 `id / sessionId / operationId`；内容 `title / description`；状态 `status / errorMessage / progress / statusDetail`；时间 `createdAt / updatedAt / startedAt / completedAt / nextRunAt`；恢复与轮次 `attemptCount / maxAttempts / autoResume / lastRound / maxRounds`。内部 [find(id)](../core/database/src/main/java/top/wkbin/tianxuan/core/database/task/AgentTaskRepository.kt#L6-L16) 存在，但不能直接拿网页 ID 查询，也不能把整条持久记录返回给网页。操作 ID 可变，时间戳没有单调版本约束。

只在将来宿主能按授权上下文、会话、网页请求和持久任务唯一绑定并去重后，才可提供以下合成对象。**六字段是测试提案，并非上游线格式。**

| 字段 | 草案要求 |
| --- | --- |
| `version` | 数字 1，未知版本拒绝 |
| `conversationId` | 与发起读取的原会话完全相同 |
| `taskId` | 与原网页请求完全相同，不是消息号、渲染号或持久主键 |
| `bindingId` | 宿主签发的不透明关联标识，绑定不可复用的持久任务世代；不是授权凭据。需事先独立获得并校验，不能从响应自证。无绑定的旧会话继续待确认 |
| `revision` | 每个绑定内单调递增的正安全整数。拒绝倒退及同版本不同状态；原状态同版本的新鲜读取可确认。不能用浏览器时钟代替 |
| `status` | 只接受 QUEUED、RUNNING、WAITING_APPROVAL、RECOVERING、SUSPENDED、FAILED、COMPLETED、CANCELLED。未确认是本地状态，不是第九个持久状态 |

- `verified_task_read` 是测试调用侧**独立提供**的来源，不读取 JSON 自称的权限。还要求本地当前读取票据、HTTP 200、六个字段完整无多余字段、三重身份精确匹配。换页、替换读取、再次失联时必须废弃旧票据；采用归约器返回的新状态后，同一票据至多处理一次。失败或无对应记录时保留首次失联时间与旧版本基线，不把旧状态显示为现状。
- 事件、聊天内容、审批列表、提交回执、取消回执、无认证数据都不能代替该读取。状态输出没有操作指令，不自动取消、批准、删除或重发。即使状态为 COMPLETED 也只描述任务记录，不证明每次工具调用都成功。
- [AgentTaskTransitionPolicy](../harness/src/main/java/top/wkbin/tianxuan/harness/task/AgentStateMachine.kt#L240-L286) 中 COMPLETED、CANCELLED 无出边。FAILED 虽列在 TERMINAL 集合中，仍有到 RUNNING、SUSPENDED、CANCELLED 的边。断线可能跨多个合法步骤，比较的是**可达性**而非单步转移。已离开 QUEUED 的同一记录不可退回 QUEUED。不能因一次 FAILED 自动重试。
- **未实现：** 宿主持久绑定、原子受理与去重、任务读取与鉴权、版本生成及其跨重启保证、未知提交的查证与留存策略、事件重放、原始报文安全解析、React 接线、取消范围或审批语义变更。夹具只接收已解码的合成对象，没有路由、网络、真实任务操作或持久化。如果不能证明身份与新鲜度，原始结果仍未知。

## 5. 可复核证据

在保留锁定依赖的 `webchat/` 中用 Node 24.24.0 与 TypeScript 5.9.2。第一条仅允许读指定测试与既有纯 TS 模块，不派生测试子进程。第二条单独检查夹具，因为工程 tsconfig 不包含测试目录。

```sh
node --permission --allow-fs-read="$PWD/package.json" --allow-fs-read="$PWD/tests/contracts/taskRecovery.ts" --allow-fs-read="$PWD/tests/taskRecovery.test.ts" --allow-fs-read="$PWD/src/taskEventGate.ts" --allow-fs-read="$PWD/src/taskUiState.ts" --disallow-code-generation-from-strings --experimental-strip-types tests/taskRecovery.test.ts
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/taskRecovery.ts
node node_modules/typescript/bin/tsc --noEmit
node --permission --allow-fs-read="$PWD" --disallow-code-generation-from-strings --experimental-strip-types --test --test-isolation=none tests/workspaceBoundary.test.ts tests/taskRecovery.test.ts
```

新增 **20/20** 通过，0 跳过；其中 7 项旧宿主投影与输入对照、2 项直接运行保留的客户端模块、11 项草案。与上一步合成夹具合跑 **36/36**；两次类型检查通过。不是现有全套测试或设备验收的总数。另在隔离副本上逐次引入 16 个单点错误，均被断言拦截：错误接受 404、错绑定、错会话、错任务、信任 SSE、倒退版本、同版冲突、退回 QUEUED、将无映射回执误改为真、假设失败总有状态文案、重复等待提示、未见运行就结束、将 FAILED 锁死、覆盖首次失联时间、丢弃票据核对、把图片当持久描述。

独立检查 Kotlin 表与草案的一致性：在同一目录运行，`TAG_DIR` 指向 v0.46.0 根目录。以下只读原始 Kotlin 文本和本地夹具，不请求服务器。固定版式的提取逻辑不替代 Kotlin 编译或数据库验证。

```sh
node --experimental-strip-types --input-type=module - "$TAG_DIR" <<'JS'
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { lost, lostAgain, newRead, observe, visibleStatus } from "./tests/contracts/taskRecovery.ts";
const root = process.argv[2] ?? "..";
const load = p => readFileSync(root + "/" + p, "utf8");
const row = load("core/database/src/main/java/top/wkbin/tianxuan/core/database/task/AgentTaskEntity.kt");
const machine = load("harness/src/main/java/top/wkbin/tianxuan/harness/task/AgentStateMachine.kt");
const values = [...row.split("object AgentTaskStatus {")[1].matchAll(/const val (\w+) = "(\w+)"/g)];
const names = values.map(([, name, value]) => { assert.equal(name, value); return name; });
const edges = machine.split("object AgentTaskTransitionPolicy {")[1].split("fun isAllowed(")[0];
const graph = new Map();
for (const [, from, targets] of edges.matchAll(/AgentTaskStatus\.(\w+) to (?:setOf|emptySet)\(([\s\S]*?)\),/g)) {
  graph.set(from, [...targets.matchAll(/AgentTaskStatus\.(\w+)/g)].map(m => m[1]));
}
assert.equal(names.length, 8);
assert.deepEqual([...graph.keys()].sort(), [...names].sort());
const scope = { conversationId: "chat-A", taskId: "web-42" };
const bindingId = "binding-A";
function apply(state, status, revision) {
  return observe(state, { source: "verified_task_read", ticket: state.ticket, httpStatus: 200,
    body: { version: 1, ...scope, bindingId, status, revision } });
}
let pairs = 0, reachable = 0;
for (const from of names) {
  const seen = new Set([from]);
  for (const via of seen) for (const to of graph.get(via)) seen.add(to);
  const known = apply(newRead(lost(scope, bindingId, 1)), from, 1);
  assert.equal(visibleStatus(known), from);
  for (const to of names) {
    const next = apply(newRead(lostAgain(known, 2)), to, 3);
    assert.equal(visibleStatus(next) === to, seen.has(to), from + " -> " + to);
    pairs++;
    if (seen.has(to)) reachable++;
  }
}
console.log({ states: names.length, edges: [...graph.values()].flat().length, pairs, reachable });
JS
```

实际输出：`{ states: 8, edges: 27, pairs: 64, reachable: 45 }`。可达数包含原地不变。64 对全部比较，不靠抽样或按状态名称猜测。
