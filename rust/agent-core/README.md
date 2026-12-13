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
