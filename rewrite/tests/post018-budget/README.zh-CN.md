# 0.1.10 输入预算：先锁名字，不预填结果

对应 `ac9883508685717e4e490009c24c1fcad10776c1`（双父 216d9c1、52cb658）。本目录是**运行前**的输入集合，不是测试报告。不会下载、编译、执行产品测试、组包或连接设备。0.1.9 没有因本预检重跑。

| Flutter 分组 | UI | 应用 | 诊断 | 依据 |
|---|---:|---:|---:|---|
| [原 0.1.8](../../build-attempts/ide-preview-01c9836/test-results.tsv) | 310 | 30 | 2 | 342 条原回执 |
| [UI22](../preview-post018-plan/ui22-tests.txt) | 18 | 0 | 0 | 目录控件 8+10 |
| UI23 | 24 | 0 | 0 | 快速打开旧目标 12、正常输入 12 |
| Dart 内置合成自检 | 0 | 8 | 0 | 包含检查任务标识、计数和编辑器彼此独立的第八项 |
| UI24 | 15 | 0 | 0 | 首帧前返回 6、入口与回归 9 |
| 只读预览组件 | 0 | 56 | 0 | 顺序与乱序 290018 的名字集合相同；组件未在主入口注册 |
| 合并后应有 | **367** | **94** | **2** | **463 个唯一名，43 份测试文件** |

前两组由 [旧门](../preview-post018-plan/plan.mjs) 读入。其余 [103 行](flutter-delta.tsv) 来自各自专项的逐名记录，按 suite、相对文件、完整测试名三个字段保存，不含通过标记。先到 392，再加 15+56；旧用例重复执行不累加。UI24 另测到的 25 项旧回归和五个自检结果均不另加。

[Rust 三列](rust-declarations.tsv) 是按 crate、Cargo 目标、模块限定名排列的**源码声明**。三树 50 份 .rs 中逐条识别 172 个显式 `#[test]`：agent-core 状态集成 3，android-bridge 单元 5（旧 2、新 3），workspace-archive 单元 11 和集成 153。嵌套的 support/list.rs、support/replay.rs 由 observe 接入，计在 test:observe 的 23 中；samples_tests.rs 由 samples::tests 接入，6 条和 test:samples 的 3 条均已在 164 内。ABI 的 64 对输入不是 64 次 Rust 测试。Rust 与 Flutter 不相加，也不拿声明替代实际 Cargo 输出。

```sh
node --test budget.test.mjs
node budget.mjs
node budget.mjs flutter < "$FLUTTER_TSV"
node budget.mjs rust < "$RUST_TSV"
```

结果表为 UTF-8、LF、四列 TSV，首行分别是 suite/file/test/result 或 crate/target/test/result，最后一列须为 pass。退出 1 表示格式错误、失败或重复行；2 表示缺名或出现未经复核的新名；0 只表示预算可读或名称集合一致。仍须单独核源码、实际命令退出码、逐条日志、平台与工件。表格可人工构造，所以本工具永不声称已执行测试。
