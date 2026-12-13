# TXSR v1：只传三项计数的合成回复

[Rust](src/lib.rs) 与 [原生 Dart](dart/summary_reply.dart) 是两份独立、纯内存的编码器和解码器。它们不发送或显示任何东西。没有真实 IPC、FFI、Android 服务、权限、Room、路径、时间读取、文件或网络访问。此格式是**新设计的合成合同**，不是 v0.46.0 的既有导出、[TXWI 输入帧](../workspace-ingress/)或任务桥；解码不会自动识别其他格式。

唯一 Rust 依赖是 [来源端检查点 0ed044d](https://github.com/xiaozhe7772222/tianxuan/tree/0ed044d401bd0b3795f42661a32e88c4724ea0eb/rust/workspace-summary-source)，源码树 `04fe70d66a65b2e21f562e2c40a82a6aa9799823`。它定义了计数类型、256 行上限、60 秒最长时窗及源端诊断。Dart 使用 `dart:typed_data`，未接入应用；这里验证原生 VM 和 Linux 主机 AOT，不声称支持 Web 数值语义。

## 字节表

一份传入的字节视图必须恰好包含一帧。所有多字节值大端，无填充。偏移均从 0 开始，范围两端包含。

| 偏移 | 类型 | 唯一允许的解释 |
|---|---|---|
| 0–3 | 4 字节 | ASCII `TXSR`，即 `54 58 53 52` |
| 4 | u8 | 版本 1，未知版本拒绝 |
| 5 | u8 | 用途 1：合成摘要，不是授权位 |
| 6 | u8 | 0：完成；1：不可用。其余拒绝 |
| 7 | u8 | 保留，必须为 0 |
| 8–11 | u32 | 绑定 1…4,294,967,295 |
| 12–13 | u16 | 轮次 1…65,535 |
| 14–21 | i64 | 同一单调时钟域的截止毫秒，不是 UTC 时间；须与独立期望值精确相等 |
| 22–23 | u16 | 仅完成：登记行数 `rows`，0…256 |
| 24–25 | u16 | 仅完成：历史标记数 `marked_owned`，0…rows |
| 26–27 | u16 | 仅完成：相邻时间相等对数 `adjacent_ties`，0…max(0, rows−1) |

| 结果 | 长度 | Rust | Dart |
|---|---:|---|---|
| 完成 | 28 | `Ok(Reply::Complete(Counts))` | `Counts` |
| 不可用 | 22 | `Ok(Reply::Unavailable)` | `Unavailable` |
| 上下文或报文非法 | 不产出合法帧 | `Err(Invalid)` | `null` |

完成但确实没有行才是 0/0/0。不可用没有正文，不能多附六个零、诊断、部分计数、行、原时间列或布尔清单。Rust 的 `Reply::from` 把来源端全部 16 个拒绝原因压成同一种不可用值；这只是类型转换，**没有发送权限**。失效的上下文连不可用也不应编码。未知状态、截断、拼接、尾部、未定义标志或非规范数值一律不作降级解析。

### 独立期望与边界

- `Window` 必须由宿主单独持有。绑定、轮次、截止值逐位匹配；确认与当前时刻来自宿主，不由报文提供。每次都先验证 `0 ≤ confirmed ≤ now < expires`，再检查 `expires − confirmed ≤ 60000`，从不把时长加到接近最大值的时间上。不接受倒置、负值或已到期的窗口。
- 编码前先验证整数宽度，不能先取低位。解码时绑定和轮次是无符号值，时间按有符号 64 位读，不经过浮点、字符串或 32 位时间。Dart 使用给定视图的偏移和长度，不能把整块底层缓冲区当成帧。调用方不得在传入前自行截断、转换或拼接。
- **这些都是格式条件，不是来源认证、完整性或防重放。** 在相同有效上下文重复解析同一帧可以重复得到同样结果。两份手工帧的 12,750 次单字节替换中有 258 次仍是合法的其他计数组合。不能据此认定数据真实、用户已同意或可以展示。仍需由受信宿主独立验证来源、用途、一次性操作和持续可见性；失焦、撤销、换绑或超时须丢弃。历史标记不表示项目、文件或目录权限。

## 合成核对

独立期望：绑定 `89abcdef`、轮次 `fedc`、确认 `0102030405060700`、当前 `0102030405060707`、截止 `0102030405060708`（此段值用十六进制）。两个不同状态的固定向量：

```text
3/2/1   545853520101000089abcdeffedc0102030405060708000300020001
无正文  545853520101010089abcdeffedc0102030405060708
```

[Rust 合同测试](tests/contract.rs)和 [Dart 合同测试](dart/summary_reply_test.dart)各自在内存中产生相同的预期字节，不依赖另一端的编码器。它们校验 5 个手工向量和 80 个非零偏移、所有前缀及多种尾部、逐字节替换、所有单独的 32/16 位路由位与 63 个正时间位、64 位极值、60,000/60,001 毫秒边界。三个计数槽分别扫满无符号 16 位范围，共 196,608 个输入；固定上下文下逐项核对全部 5,658,113 个合法三元组。不是说穷举了全部非法帧。[来源侧测试](tests/provenance.rs)区分真实零计数、清理失败和不同原始合成行得到同一计数，不传出原行。

跨语言序列：对 n=1…65,535，轮次取 `(40503 × n) mod 65536`（依次覆盖所有非零轮次），绑定、轮次和截止分别由 2、1、4 个大端字组成：`[n xor A5A5, n]`、`[轮次]`、`[n and 7FFF, n, n xor 5A5A, n]`。按完成、不可用的顺序各测一次。完成计数为 `r=n mod 257`、`m=(17n) mod (r+1)`、`t=(61n) mod max(1,r)`。每端都**逐字节**对照 131,070 帧及解码结果。打印的 FNV-1a 32 位汇总仅作运行标签，不用来代替逐字节断言，更不是报文校验字段。

```text
TXSR-CROSS 131070 3276750 3fbf5088
```

## 离线复验

Rust 1.85.1、Dart 3.14.3，在此目录执行。没有下载步骤，不用 pub 或 Flutter；测试常量为合成数据，AOT 程序放在独立临时目录。

```sh
cargo fmt --all -- --check
cargo test --locked --offline -- --nocapture --test-threads=1
cargo test --locked --offline --release -- --nocapture --test-threads=1
cargo clippy --locked --offline --all-targets -- -D warnings
cargo clippy --locked --offline --target aarch64-linux-android --lib -- -D warnings
cargo build --locked --offline --target aarch64-linux-android --release --lib
dart format --output=none --set-exit-if-changed dart
dart analyze --fatal-infos dart
dart --disable-dart-dev dart/summary_reply_test.dart
out=$(mktemp -d)
dart compile exe dart/summary_reply_test.dart -o "$out/txsr_tests"
"$out/txsr_tests"
```

ARM64 仅交叉编译 Rust 静态库归档（rlib），不是动态库链接、APK 打包或设备运行。此步不新增按钮、页面或任何可访问真实数据的入口。
