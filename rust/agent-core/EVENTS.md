# R3 · HarnessEvent 字段与使用点

基线 `v0.46.0`（`4fd6a503b33ec1888824957bfdbbd71735716024`）。源码根路径：`harness/src/main/java/top/wkbin/tianxuan/harness/` 和 `feature/chat/src/main/java/top/wkbin/tianxuan/ui/chat/`。Koin 装配在 `harness/src/main/java/top/wkbin/tianxuan/di/harness/KoinModule.kt`，见 110–115、227–267、312–314、385–393、408、488–494、541–549 行。

## 对应关系

- [字段表](tests/fixtures/harness-events.tsv) 对照 `events/HarnessEventBus.kt:15–137` 和 `src/event.rs`。12 个变体合计 67 处构造字段，含每个变体的 `sessionId`、`timestamp`，在 Rust 中收拢为共用的 `Event` 外层；其余 43 处字段分别进入 `Payload`。8 个有默认值的参数通过 6 个构造方法复现。必须显式传入但可为 null 的 `entryId` 和两处 `operationId` 不编造缺省值。
- [引用表](tests/fixtures/harness-event-references.tsv) 记录指定字面模式的源文件和行号。先按路径与 Git blob 核对全部 1,113 份 `.kt`，再查构造、类型判断、`logAsked`、`logDecided` 和 `eventBus.events.collect`。生产代码有 19 个直接构造点，其中 14 个在 harness，5 个是历史合成。字面扫描不能证明每条路径运行过，也不是反射或任意别名的语义分析。
- 保留 String 结果，不假设所有上游结果都已封闭枚举。时间、用量和时长是有符号 64 位整数，不能在后续 JS 桥中不加检查地转成 Number。字段可能含路径、提示或错误详情，不默认派生 Debug，不将明文详情写入日志。

## 每类事件的来源与语义

| 事件 | harness 构造位置 | 迁移边界 |
| --- | --- | --- |
| OperationStarted | `operation/OperationCoordinator.kt:79` | 换主事务完成后才发出；无输入且复用活动运行时不新发。 |
| OperationFinished | 同文件 77、234 | 接管时先发旧运行的 aborted，再发新的 Started。正常结束前核对运行所有者；结束不等于成功。 |
| ProviderRoundStarted | 同文件 99 | 意图先保存；这处调用没传 modelId，不根据 UI 选中项补造。 |
| ProviderRoundSettled | 同文件 111 | 先处理消息、用量与运行快照；entryId 可以为空，缺失用量原值为 0。 |
| ToolCallStarted | 同文件 132 | 取消息 ID，工具名缺失回退为 tool。 |
| ToolCallSettled | 同文件 152 | 等待审批也能生成此事件；必须结合工具回执识别等待，而非直接归类失败。 |
| ApprovalRequested | `ToolExecutor.kt:204` | 请求写库后才通知；approvalRequestId 是实际存储行 ID。 |
| RecoveryApplied | `recovery/RecoveryManager.kt:63`、`ToolExecutor.kt:1545` | 也可能只是文件超出快照上限（checkpoint_incomplete），并非恢复成功。 |
| PermissionRequired | `ToolExecutor.kt:622` | WRITE_SETTINGS 提示；不能据此断言已授权或修改成功。 |
| PlanStepProgress | `dual/DualAgentCoordinator.kt:428` | 保留 status.name、依赖顺序和可空结果摘要。 |
| ApprovalAsked | `events/ApprovalAuditEvent.kt:70` | 审计事件使用独立生成的 requestId。`ApprovalPolicyEngine.kt:227–235` 未接住返回值，又为审批行生成新 ID。不得按同一 ID 关联。 |
| ApprovalDecided | `events/ApprovalAuditEvent.kt:91` | 写入器使用枚举 name（如 ALLOWED_ONCE）；扫描未发现直接调用 `.logDecided(`。有定义和显示分支不等于生产路径已发出，更不等于审批已落库。 |

## 消费者与非目标

1. `ChatViewModel.kt:77,150–171,293–317` 按会话保留最近 160 条实时事件，权限提示另用容量 8 的流。分支刷新依赖事件变化。`ChatScreen.kt:270–290` 在用户点按后进入设置，事件本身不执行授权。
2. `ChatViewModel.kt:1356–1460` 只合成早于实时事件最小时间且 ID 不冲突的消息；仅合成 OperationStarted、两种 ProviderRound 和两种 ToolCall。历史合成使用 hist- 前缀、零输入量和正文 UTF-16 长度作输出量，不能并入真实计费台账。
3. `ChatWorkbenchPanels.kt:952–1039,1379–1460` 按开始事件分组，按调用 ID 原地配对，处理缺失的开始事件。其他事件归入生命周期展示。对照 `RuntimeTimelineGroupTest.kt`、`OperationCoordinatorTest.kt`、`HarnessRecoveryIntegrationTest.kt` 的源文件，不代表运行了 JVM 测试。
4. `HarnessEventBus.kt:143–155` 是进程内观察流，replay=0，额外容量 256，溢出丢最旧。不得依赖该流实现权限、计费、幂等或崩溃恢复。R3 仅实现值类型，不改 Kotlin、建立跨语言序列化格式、启动订阅、接入 Android 或改写 UI。

## 重验

在本 crate 目录，用只含基线 Kotlin 源码且未生成额外 .kt 的干净源码树执行：

```sh
cargo test --locked --offline
node tools/harness-events-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/harness-events.tsv -
node tools/harness-events-fixture.mjs "$TIANXUAN_V0460" --references | diff -u tests/fixtures/harness-event-references.tsv -
```

## R4 · 进程内实时订阅

`src/event_bus.rs` 对应 `HarnessEventBus.kt:143–155`。用 Rust 标准库实现共享队列，不依赖网络或运行时框架。无订阅不缓存，晚加入不补历史，按发布顺序保留重复事件，不按时间戳排序。超过 256 个未消费事件时，仅落后的订阅者丢失最旧事件；全部读完或最后一位读者离开时释放队列所持引用。

`EventBus::emit` 不等待读者处理完成或腾出队列。共享状态在短临界区内更新，唤醒在锁外执行。订阅者可 `try_recv()` 或 `recv().await`。取消尚未完成的等待不消费消息；丢弃订阅解除注册。上游异步消费在 Rust 中用 Future 表达，不承诺两种调度器的唤醒时刻完全相同。

`cargo test --locked --offline --test event_bus` 含 8 项测试：无订阅与晚加入、255/256/257/1025 的溢出边界、积压释放与编号复用、重复与倒序时间戳、取消等待、替换唤醒器、4 个生产线程的共同顺序、20,000 步确定性订阅变动与独立有界队列模型对照。尚未接入 Kotlin 生产者、Dart 消费者、平台通知、跨进程持久化或真实设备。
