# TianXuan Agent Core · Rust

基线：上游 `xiaozhe7772222/tianxuan` 的 `v0.46.0`，提交 `4fd6a503b33ec1888824957bfdbbd71735716024`。此 crate 尚未接管 Android 的运行入口。

## R1 · 持久化任务状态

- `AgentTaskEntity.kt:44–57` → `src/status.rs`：8 个存储值和 ACTIVE、RECOVERABLE、TERMINAL 三组分类。未知值不回退成可运行任务。
- `AgentStateMachine.kt:240–287` → `Status::allows`、`Status::allows_all`：比较并写入前，预期集合必须非空，且每一个来源都允许到达目标。FAILED 属于终态分类，但允许显式重试。COMPLETED 和 CANCELLED 不得重新启动。
- `tools/task-status-fixture.mjs` 仅读两份指定 Kotlin 文件，按固定 Git blob 校验内容后生成表格。测试逐项对照 64 个有序状态对和 2,048 个「来源集合 × 目标状态」组合。测试不执行上游 Kotlin，也不连接数据库、设备或模型服务。

在本目录执行。最后一项需要原版源码目录，检查已提交的表格没有漂移：

```sh
cargo test --locked --offline
cargo fmt --all -- --check
cargo clippy --all-targets --locked --offline -- -D warnings
node tools/task-status-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/task-status.tsv -
```

## R2 · 任务记录、写入意图和恢复条件

| 上游源码位置 | Rust 接口 | 检查范围 |
| --- | --- | --- |
| `AgentTaskEntity.kt:17–41` | `task::Task` | 19 个字段，名称、顺序、类型、可空性与新建默认值 |
| `AgentTaskRepository.kt:18–40` | `task::Transition`、`task::Checkpoint` | 11 个变更字段和 7 个检查点字段 |
| `AgentStateMachine.kt:18–185,191–235` | `NewTask::queued`、`Action::transition`、`Checkpoint::new`、`Task::recovery`、`active_for_session` | 7 种状态写入、新建与标题、尝试次数、进度、过期等待和会话内优先级 |
| `AgentTaskDao.kt:20–24,32–59,64–84` | `Transition::apply`、`Checkpoint::apply`、`active_for_session` | ID 与原状态的条件更新、覆盖与保留规则、创建时间排序 |
| `AgentStateMachineTest.kt` | `tests/status.rs`、`tests/task.rs` | 审批恢复不重复计次、终态防重启、恢复授权与时间、非法边 |

`title` 以 UTF-16 码元保留 Kotlin 截取 80 个码元时可能留下的孤立高代理项。时间由调用者注入，单位为毫秒。审批后续跑必须显式设置 `increment_attempt: false`。空操作 ID 在普通状态变更中保留原值，在检查点中清空原值。进度最多 0.99，不能据此推断任务完成。

在本目录执行上面的 Rust 检查，并使用支持 `node:sqlite` 的 Node.js（本次使用 24）复验：

```sh
node tools/task-rows-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/task-rows.tsv -
```

脚本核对 4 份源码的 Git blob，从固定 Kotlin 声明对照 37 个字段，在内存 SQLite 对合成数据运行原 DAO 的两条条件更新语句，展开状态列表参数；8 个起始状态 × 7 个变更和 1 个检查点，共 64 组。Rust 逐字段比较受影响的行及是否更新。另测 768 组「状态、会话归属、是否自动恢复、尝试次数、到期时间」条件。

**范围和差异**：这是独占内存行的纯逻辑，不替代事务或权限校验。计数超出 i32 表示范围时拒绝变更，防止负数重开恢复额度；这是额外保护，不宣称损坏行与 SQLite 行为相同。未接入 Room 迁移、持久化读写/订阅和删除、运行队列、并发进程、日志、Kotlin 调用桥、Flutter 界面或 APK。未运行 Android/JVM 原版测试；SQLite 夹具验证不能替代设备联调。

## R3 · 运行事件

[逐字段和调用点核对](EVENTS.md)。本步迁移事件值类型，不把事件通知当作审批决定、可重放指令或真实计费数据。

## R4 · 实时订阅

[进程内实时订阅](EVENTS.md#r4--进程内实时订阅)提供可取消等待、迟到订阅不重放、慢读者溢出丢旧值的多订阅者队列。仍不替代持久化控制面。

## R5 · 活动运行、审批归属与晚到回执

`src/operation.rs` 对应 `operation/OperationModels.kt`、`operation/OperationCoordinator.kt:237–264,303–331`、`HarnessLoop.kt:215–219`。 [操作字段表](tests/fixtures/operation.tsv)列出 15 个存储标识、12 个快照字段及三种 Room 记录的全部 37 个字段。后者是**借用视图**，用 `<outside-view>` 标出本策略不读取、仍由存储层负责的字段；并非全表迁移。持久化 JSON 由调用方解码，不可解码须传 None，不得用空的成功快照代替。

1. 查询新鲜的 lane 和 operation。会话、lane 名和 currentOperationId 都必须匹配；历史运行行本身不提供任何权限。
2. `matches_approval` 只匹配身份，供过期清扫和在用请求共同使用。操作状态与阶段必须均为 waiting_approval，且非空调用 ID 同时匹配挂起项及快照；可选的运行 ID 和快照审批 ID 一旦存在就必须一致。
3. `single_pending` 另查 pending 与严格大于当前时间的过期时间，匹配多行时不作选择。旧记录的空绑定不放宽调用 ID。晚到的其他工具结果可写入历史，不能解除当前等待。
4. 本步不审批、不认领、不执行。调用方仍要在会话锁内重读所有权及原始请求，验证有效期、参数和工作区，执行条件更新。协议字段不是授权凭据。

```sh
cargo test --locked --offline --test operation
node tools/operation-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/operation.tsv -
```

使用 7 个固定 Git blob 复验。8 个测试含 10 处身份条件的 1,024 个组合、旧版无绑定记录、重复待审批、过期边界、损坏快照、旁路回执和运行更替。仅验证 Rust 策略，不替代上游 Room 并发集成测试。

## R6 · 工具身份、超时表和悬空调用修复计划

- [工具表](tests/fixtures/tool-policy.tsv)核对 `HarnessMessage.kt` 的 31 个枚举及序列化名、`HarnessApiMapper.kt` 的输出名与 `guard/ToolTimeoutPolicy.kt` 的毫秒数和强制开关。BASE、PROCESS、ASK_USER 不走外层工具超时。这里只复现配置，不实现超时执行器或其错误文本。
- `Tool::from_persisted` 精确匹配，未知值不猜测。`Tool::legacy_lookup` 单独保留上游历史分派逻辑：裸 mcp 和未知输入回落 BASE，use_capability 和带小写 mcp__ 前缀的工具按 MCP 分类。这不是执行许可；须保留原始工具名，不能将未知名称直接用于执行。
- `effects/ToolReplayPolicy.kt` 只把 READ、HISTORY_SEARCH、HISTORY_READ 列为可重放类型；原始名以 mcp__ 开头则一律不可重放。`effects/DanglingToolCallPlanner.kt` 排除所有已有回执的调用（含等待审批的占位回执），保留其余调用中各 ID 第一次出现的顺序。用户停止时全部生成中断说明，进程异常时也只产出只读候选，不执行任何动作。
- [4 条恢复说明](tests/fixtures/recovery-notices.tsv)逐字核对 `effects/ToolRecoveryNotice.kt` 的标识、错误码与文案。实际写入失败回执仍由持久层负责。此逻辑不同于 `RecoveryManager` 针对尚未完成的活动操作所做的分支核验。

```sh
cargo test --locked --offline --test replay
node tools/replay-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/tool-policy.tsv -
node tools/replay-fixture.mjs "$TIANXUAN_V0460" --notices | diff -u tests/fixtures/recovery-notices.tsv -
```

## R7 · 运行中断核验

[逐分支决策与 16 个上游集成场景](RECOVERY.md)。`recovery::plan_lane` 仅选择如何处置一条分支的遗留状态，不执行工具，也不认领审批。

## R8 · 审批冻结、认领与执行前复核

- [15 个字段](tests/fixtures/approval-fields.tsv)来自 `AgentApprovalEntity.kt:15–41`，保留 6 个状态标识、可空运行绑定和旧记录的 `Long.MAX_VALUE` 截止时间。只给新请求选择时长：普通工具 10 分钟，提问 30 分钟。过期判断直接读存储值，等于当前时间即过期。过期文案按原版固定显示 10 分钟。
- `ApprovalPolicyEngine.kt:227–252,276–280`、`ToolExecutor.kt:1096,1777`：使用固定版 RustCrypto `sha2` 对原始 UTF-8 参数求 SHA-256，不能重排 JSON、删空格或做 Unicode 归一化。[10 组独立摘要](tests/fixtures/approval-hashes.tsv)由 Node 内置加密库生成。旧记录的空摘要仅跳过摘要比对，不放宽归属、工作区或有效期要求。
- `approval/ApprovalResumePolicy.kt` 与 `HarnessLoop.kt:958–989,1472–1560`：等待会话槽时不得替换请求。普通审批不能代答问题，提问不能转为工具批准；拒绝和校验失败都只生成回执计划。批准工具后须在变更锁内重读截止时间、工作区、活动运行和认领后的完整记录；只有状态和解决时间允许按认领发生变化。
- 首次构建需要先用 `cargo fetch --locked` 填充依赖缓存，然后再离线验证。固定 6 个 Kotlin 文件的 Git blob 并复验字段、状态、时长及摘要向量：

```sh
cargo test --locked --offline --test approval
node tools/approval-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/approval-fields.tsv -
node tools/approval-fixture.mjs "$TIANXUAN_V0460" --hashes | diff -u tests/fixtures/approval-hashes.tsv -
```

本步只验证纯逻辑。`compare_and_claim` 是内存条件更新，不能替代 Room 原子写入及行数检查；会话槽互斥、变更锁、JSON 对象校验、不可重放操作的意图记录、取消清理及实际执行仍未接入。没有调用模型或工具。

## R9 · 仅本会话的精确授权

| 源码 | 本步对应行为 |
| --- | --- |
| `approval/SessionApprovalGrants.kt:12–57` | [31 项逐工具对照](tests/fixtures/grants.tsv)。仅有普通风险 `normal` 下的 write、edit、base、process、download、build_script 能记住。会话、工作区和 SHA-256 摘要不得为空；原请求必须 pending。 |
| `ApprovalRequestCard.kt:75–86,107–142` | 勾选默认关闭，`can_remember` 只判断资格；展示、勾选、重新检查到期时间和防重复提交仍是 UI 的职责。 |
| `HarnessLoop.kt:1483–1509` | 仅消费 R8 原始的有效工具批准。必须用户明确勾选、执行成功、结果已提交且最终审批状态写入成功；记忆时再次核对截止时间和原始参数摘要。失败、拒绝、用户问答和未落库都不记。 |
| `ToolExecutor.kt:143–194` | PLAN 硬拦截先于授权；后台任务不继承授权；会话记录须新鲜且工作区一致；原始工具名若存在必须逐字匹配规范名。查询参数取自当前 `JsonObject.toString()`，不能直接使用供应商原始文本。 |
| `KoinModule.kt:332`、`HarnessLoop.kt:527–549` | 单进程共享实例；删除会话时撤销。每会话最多 64 条，重复确认移到末尾，命中查询不刷新。保存工作区、工具、风险和摘要，不存参数原文。授权写入后不使用请求的等待截止时间来定期淘汰。 |

```sh
cargo test --locked --offline --test grants
node tools/replay-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/tool-policy.tsv -
node tools/grants-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/grants.tsv -
```

7 份源码及测试文件按 Git blob 校验。8 个 Rust 测试覆盖全部 31 种工具 × 2 种原名形态 × 7 种风险输入、授权写入的 24 个组合、执行前门槛的 40 个组合、目录与命令不得扩大匹配、容量、撤销和重启。未启动 Room、Robolectric、外部工具或进程。`Settlement`、`Gates` 必须由可信宿主提供，不能从模型接收。缓存不代替审批策略或实际提交，跨线程共享时宿主仍须加锁。

## R10 · 模型请求重试与取消

[请求级状态、8 类异常分支、重发条件和未接入项](PROVIDER.md)。本步仅计算单轮下一步动作，不直接发请求、重放工具或操作设备。无论宿主采用什么隔离环境，模型都不继承宿主权限；审批、工作区边界、脱敏和取消必须由独立且可信的宿主执行。

## R22 · 历史消息与单行映射

[7 类消息、58 个构造字段、嵌套引用与 JVM 差分](MESSAGE.md)。只处理内存值，不读取 Room、不把界面事件或旧消息当作授权，不发起任何请求。

## R25 · 本地上下文窗口

[模型登记、厂商回落与窗口上下界](CONTEXT.md)。纯离线旧版规则，不查询实际服务。

## R43 · 会话组装第一道输入检查

[设置观察值、取消与普通历史折叠的纯 Rust 接口](SESSION.md)。目前只在离线 Rust 测试中接到已有折叠决策；本步没有把会话组装加入 APK。

## R52 · 一条命令检查 R43–R51

[`session_probe`](examples/session_probe.rs) 只在本地内存中运行。依赖已按 `Cargo.lock` 缓存后，在 `rust/agent-core` 执行：

```sh
cargo run --quiet --locked --offline -j 1 --example session_probe -- 51
# ok:r51 keep=1 rows=2 shortened=1 est_bytes=1530
cargo test --locked --offline -j 1 --example session_probe -- --test-threads=1
```

`51` 使用三行固定合成历史、已观察的两行返回窗口及显式空摘要，调用一次 [`preview_payload`](src/session/payload.rs)。输出依次为保留起点（从 0 计）、返回行数、A205 正文缩短行数及 A220 的本地估算字节数。退出码 0 只表示这条合成路径到达预算检查，不代表已压缩、保存、发送或获准执行。

将 `51` 换成 `43` 至 `50`，可以检查上游停止能否传到同一个出口。示例根据实际返回的错误类型报告首次停止，而不是把输入 ID 拼成结果。比如 `43` 同时有后续知识路线信号，仍只输出 `stop:r43:settings-cancelled`。这八种预期停止均退出 1，不输出预算。

| ID | 模拟的首个停止点 |
| --- | --- |
| 43 / 44 | 压缩开关读取取消 / 显式知识引用，普通路线停止 |
| 45 / 46 | 召回选择取消 / 没有已观察的全局意图值 |
| 47 / 48 | 系统层未读 / 正保留起点却没有返回窗口 |
| 49 / 50 | 新摘要层取消 / 返回行含未处理的空媒体占位 |

仅接受一个上述 ASCII ID，其他情况只输出 `invalid-id`，退出 2。无标准输入、真实文本、工具行、模型调用、图片处理、存储或网络。没有新增库导出或修改桥接、APK。`R43–R51` 的观察值含义和未实现部分见[会话边界](SESSION.md)。
