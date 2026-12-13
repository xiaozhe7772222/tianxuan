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
