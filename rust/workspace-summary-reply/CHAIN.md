# 从模拟游标到 Dart：为什么 7 帧不能证明 18 次尝试都在

这里只增测试，不改 Rust 或 Dart 库，不注册服务或界面，也不申请权限。没有运行时文件输入、传输、调用平台或实际清理操作。来源是 [#41 的合成游标报告](../workspace-summary-source/REPORT.md)；回复仍是 [#39 的 TXSR v1](README.md)。本次测试以提交 `c7046b58e0aea00c0f45ddeffa3db9961778d283` 为准。

- [Rust 测试](tests/chain.rs)对每个动作仅调用一次 `Source::scan_report`，用 `first_error()` 核对首错，消费 `retain()` 决定是否生成帧。不再手工检查清理回执。只有保留的结果才进入编码器；`None` 无帧，编码失败则测试失败。
- [同一份 Dart 常量](dart/chain_vectors.dart)通过 Rust 的 `include_str!` 在编译时嵌入测试。Rust 重新生成**完整文本**并逐字比对。Dart 直接导入这个常量，[独立测试](dart/summary_chain_test.dart)使用另列的预期顺序、路由、时刻、状态和计数来调用 `decode`。不需要两个进程相互通信。
- 每行格式是“动作号、绑定、轮次、帧的十六进制或减号”。只有最后一列为十六进制时才有 TXSR 帧。减号代表没有任何帧，不是不可用包、空计数或解析失败。前三列和减号都只是本测试的本地证据，不是线上协议，也不建立运行时日志。

## 每次动作

A、B、C、D 分别为独立的合成绑定 `89abcdef`、`80000001`、`00000001`、`ffffffff`。同一绑定复用同一个 Rust 实例。每轮取合成时刻 `0x0102030405060700 + 16 × 轮次`，截止为该时刻后 8 毫秒。检查仍由已有库执行，没有增加新的时窗协议。

| 动作 | 绑定 / 轮次（十进制） | 来源结果 | 保留 |
|---|---|---|---|
| 01 | A / 1 | 极小有符号时间及并列时间 | 完成 3/2/1 |
| 02 | A / 2 | 第二行标记 2，InvalidCell，清理确认 | 不可用 |
| 03 | A / 2 | 重试，WrongRound | 无帧 |
| 04 | A / 2 | 完全相同的重试，WrongRound | 无帧 |
| 05 | A / 3 | 读取正常结束且关闭，确实为空 | 完成 0/0/0 |
| 06 | A / 4 | 没有当次同意，NotAuthorized | 无帧 |
| 07 | A / 5 | 第二行取标记时失败，Failed，清理确认 | 不可用 |
| 08 | A / 6 | 第二行取标记前取消，Cancelled | 无帧 |
| 09 | A / 7 | 256 行均标记，时间相等 | 完成 256/256/255 |
| 10 | A / 8 | 第 257 个位置，TooManyRows，清理确认 | 不可用 |
| 11 | A / 9 | 同 02 首错，但缺清理回执 | 无帧 |
| 12 | A / 10 | 上一轮清理不明，Detached | 无帧 |
| 13 | B / 1 | 关闭恰在截止，Expired | 无帧 |
| 14 | B / 2 | 仅单文件用途，NotAuthorized | 无帧 |
| 15 | B / 3 | 关闭失败，Failed | 无帧 |
| 16 | B / 4 | 上一轮关闭失败，Detached | 无帧 |
| 17 | C / 1 | 推进期间撤销，Detached | 无帧 |
| 18 | D / 1 | 新绑定，两行时间不同且均未标记 | 完成 2/0/0 |

**两个反例。** 分别不执行 03、04 再重放，得到的 7 帧、178 字节依次完全相同，甚至无法靠帧区分漏掉哪一次。保留本地动作号才能在此固定夹具中检测缺项。其次，02 与 11、07 与 15 的源端首错各自相同；只按首错转换都会得到不可用值。本测试仅允许在已确认匹配的前台清理回执下，把脚本中三类普通来源故障记为不可用，不能用一个相同的首错推定后来清理成功。这个选择只为模拟用例服务，**不是实际的授权策略**。

Dart 逐一拒绝 103 个改动：各位置删去、重复、替换为下一项各 18，交换相邻项 17，改变保留状态 18，把已有帧删成减号 7，破坏保留位 7。即使补入同路由、格式正确的不可用帧，也不能填补一个应无帧的动作。

## 仅复跑小链

在本目录使用 Rust 1.85.1 与原生 Dart 3.14.3，不必重跑大规模组合：

```sh
cargo test --locked --offline --test chain -- --nocapture --test-threads=1
cargo test --locked --offline --release --test chain -- --nocapture --test-threads=1
cargo clippy --locked --offline --test chain -- -D warnings
cargo check --locked --offline --target aarch64-linux-android --test chain
dart analyze --fatal-infos dart/summary_chain_test.dart dart/chain_vectors.dart
dart --disable-dart-dev dart/summary_chain_test.dart
out=$(mktemp -d)
dart compile exe dart/summary_chain_test.dart -o "$out/chain_test"
"$out/chain_test"
```

Rust 与 Dart 都应报告 `TXSR-CHAIN 18 4 3 11`，Dart 另报 `TXSR-CHAIN-MUTATIONS rejected=103`。这证明两端对**固定合成记录**达成一致，不能证明真实来源可信、传输完整或真实用户执行过某个动作。ARM64 仅检查编译，不在设备运行。
