# 普通应用预览报告的只读封包 TXRP v1

**这次是 Rust 编解码和本地回包核对，不是已部署的 Android ABI。** 成功解码只表示格式合法。即使一段输入与格式完全一致，也不能从它生成应用报告、提供项目权限、指定后端或改变授权状态。显示值只来自[上一阶段的当前实例报告](PREVIEW_REPORT.zh-CN.md)。

## 1. 当前预览究竟可以调用什么

核读 [5edcdc0 的平板预览](https://github.com/xiaozhe7772222/tianxuan/tree/5edcdc0e342a4a1d804b4ac64fcf599199ae45df) 及 [683cb58 的云端桥](https://github.com/xiaozhe7772222/tianxuan/tree/683cb583269c804d7a50a610c40137eec79a76b4/rust/android-bridge)。两者的三个 android-bridge 文件 Git blob 一致。下表核对的是这些版本的源文件，不是对任意已安装 APK 的二进制断言。

| 文件和行号 | Git blob | 当前边界 |
| --- | --- | --- |
| rust/android-bridge/Cargo.toml:1–12 | ba924b4ca797fff23dacabd23ab46f211f8ad87b | 产物 tianxuan_android_bridge，cdylib、rlib；仅依赖 agent-core。 |
| rust/android-bridge/Cargo.lock:5–14 | d9efc32fef573325a48734fe7ef58b2e636655b4 | 锁文件也只有 agent-core 与 android-bridge，没有 runtime-core。 |
| rust/android-bridge/src/lib.rs:5–33、35–67 | f14c4373500a3938b5a1667d1435246542516dab | 两个具名 C 导出，下表逐一列出。测试遍历八种任务状态的有序组合及非法编号。 |
| rust/agent-core/src/status.rs:4–26、65–80 | 1dfe28f7ea97dc38d6cd9113aa32cfa70b3730c4 | 任务状态与允许的转移，不是应用权限检查。 |
| tablet_app/lib/task_bridge.dart:4–35 | 17ff45ebfab0954b17cb44b6894ae8b1e7417dc6 | Android 才加载 libtianxuan_android_bridge.so；Dart 查找上述两个函数，要求 ABI 恰为 1。 |
| tablet_app/lib/main.dart:7–31、48–78 | 5eb09191e0c8e4f7be58bcce76f3e98ff0404e8c | 启动只试 0→1 和 6→1，显示任务策略状态。IdeShell 只传 controller，未注入报告。 |
| tablet_app/tool/stage-native.mjs:6–19 | d0ccedf2b24f270dd74fbfc74aa970e2c83bcd48 | 只为 aarch64-linux-android 构建并复制 android-bridge 动态库；本次没有运行它。 |
| [e97c51d](https://github.com/xiaozhe7772222/tianxuan/tree/e97c51d0a23dc6932c94a66baa74ddef08141f5d/rust/runtime-core) 的 src/preview_report.rs:76–264 | f8c785946d8bb85215886869ff2719c2b6686dbe | 一次性观测、可信普通应用路径、单调时钟和终止状态。这里通过组合复用，不复制其四条 JSON 样例。 |

| 已有符号 | 参数和返回 | 不能用作 |
| --- | --- | --- |
| tianxuan_bridge_abi_version | 无参数，返回 u32 的 1；Dart 为 Uint32 | TXRP 支持检测、运行就绪、应用权限或项目身份 |
| tianxuan_task_transition | from、to 均为 u32；返回 i32：1 允许，0 不允许，-1 未知编号。Dart 对其他结果抛错 | 报告数据通道。尤其不可把任务转移允许当作文件授权 |

任务编号 0–7 依次为 Queued、Running、WaitingApproval、Recovering、Suspended、Failed、Completed、Cancelled。未新增编号、改变错误语义或更改现有 ABI 版本。**现有桥没有报告 API。** 未来若接入，需单独约定版本协商、实例所有权、不可拆分的同轮传输及撤销，不得借用任务转移接口。

## 2. 固定格式

`preview_wire::UntrustedFrame` 的 v1 长度必须恰为 32 字节。偏移自 0 起；所有多字节整数按小端无符号编码。没有可选尾部、字符串、填充区扩展、UID、路径、项目名、凭据、设备号或授权位。

| 字节 | 字段 | 规则 |
| --- | --- | --- |
| 0–3 | magic | ASCII TXRP，十六进制 54 58 52 50 |
| 4 | version | 只能为 1，是封包版本，与任务桥 ABI 独立 |
| 5 位 0 | opened | 本轮本示例确实打开文档时置 1 |
| 5 位 1 | committed | 本轮本示例确实提交用户编辑时置 1 |
| 5 位 2–7 | 其他位 | 必须全为 0。没有可编码特权、运行后端或 PTY 的位 |
| 6–7 | reserved | 两字节均须为 0 |
| 8–15 | binding | 非零 u64。宿主为一次应用运行、一个示例实例、一个授权周期的组合分配新标签，不以名称或路径生成 |
| 16–23 | round | 非零 u64。本地 Channel 从 1 开始按有效新轮递增，不回绕 |
| 24–31 | until_ms | 非零 u64。可信宿主同一单调时间域的排他截止点，不是 UTC，也不是收到后再延长的时长 |

两位均为 0 只表示没有这两项肯定证据，不表示拒绝。实际事实还必须与活跃报告逐位相符，不能借改变位值添加或隐藏已确认的事实。其他五项能力始终未经本模块检查。无有效报告时不生成替代「全零成功包」。

`encode` 和 `decode` 使用固定数组与逐段转换，不依赖 Rust 结构体布局。`words` 和 `from_words` 等价于按顺序读写八个小端 u32；每个 u64 先低 32 位、后高 32 位。它是可无损搬运的数值表示，不定义函数签名。接收侧若需要还原完整 u64，不能先通过 JavaScript Number 合并。多个独立读取可能跨轮次，不能随意拼接。

合成向量仅覆盖一条打开事件，binding 为 0x0123456789abcdef，round 为 1，until_ms 为 0xfedcba9876543210：

```text
5458525001010000efcdab896745230101000000000000001032547698badcfe
50525854 00000101 89abcdef 01234567 00000001 00000000 76543210 fedcba98
```

第一行是字节，第二行是八个 u32 的数值，二者不得按相同字符串切片理解。测试另用 Node 的 BigInt 小端读写独立核对过这一向量。

## 3. 只有本地报告可以展示

1. 可信宿主按当前真实绑定创建 `Channel`。数值标签是关联信息，不是秘密，不证明身份。只有本地可信所有者可以驱动开始、发布和失效。不能把这些接口原样开放为脚本可调用的断言。
2. `begin` 清除旧显示和回调，取得 #14 的一次性 Round。输入只描述时间窗口，不启动观测或文件操作。宿主收集本来就已发生的同轮真实事件，无事件则保留未观测。
3. `publish` 先用原 Source 核验观测对象、普通应用路径和截止点。只有本地报告成立才返回一枚**仅宿主保管**的 Callback 和一份封包。此时 `current` 仍为空。Callback 不编码、不可克隆、不是整数或外部句柄。
4. 若需要核对传输后的结果，宿主用原 Callback 和收到的字节调用 `accept`。先核对本地对象，再重查本地时间和报告，再严格解码，比对绑定、轮次、截止点和事件位。不同绑定或已被替换的回调不能改变新轮或其时钟。匹配的回调在首次尝试即消费，包括收到损坏数据时。
5. 此后 `current` 每次重查时间，且**只借出原来那份本地报告**。它不会将解码的字段重建为 Report。原始字节即使是合法向量也无法单独完成这一步。开始新轮、撤权、重启、切换项目、释放、过期或时钟倒退均不得保留旧显示；宿主负责在相应时刻主动更新 UI，不存在后台计时器。
6. 这不是签名、加密、远端认证或设备证明。若宿主未正确关联应用和项目、伪造事实、重复分配数字标签或复用被复制的显示字符串，本模型不能替宿主证明来源。即便两个数字标签及帧内容碰巧完全相同，旧 Callback 也不能换到新实例使用。完全相同的字节本身无法区分副本；能够展示的仍只能是已在当前实例成立的事实。

## 4. 失败结果

| 错误 | 含义 |
| --- | --- |
| Malformed::Length、Magic、Version | 非固定长度、标记错误或版本未知 |
| Malformed::UnknownFlags、Reserved | 未知位或保留字节非零 |
| Malformed::ZeroBinding、ZeroRound、ZeroDeadline | 关联、轮次或截止点为零 |
| Lifecycle | 沿用 #14 当前轮、时间窗口、路径确认和终止检查；只传播受限错误类别 |
| RoundExhausted | 下一轮会回绕，不产生标识，不再交付旧结果 |
| StaleCallback | 不属于本地当前待核对回调，先于任何外部数据和时间处理 |
| NoLiveReport | 本地已经没有有效报告，如核对时已到截止点 |
| BindingMismatch、RoundMismatch、DeadlineMismatch、EvidenceMismatch | 格式正确，但与当前绑定、轮次、截止或本地任一事件不一致 |

失败不代表「未获 Root」或「项目拒绝写入」。对于过时回包只丢弃该回包，不能覆盖另一个合法的较新结果。对于当前轮失败或 `current` 为空、报错时清空对应显示；重试必须获得新观测，不能重放旧封包。

## 5. 复验

从 crate 目录执行，Rust 1.85.1。新增 12 项集成测试、1 项轮次溢出单元测试、1 项回调不可重复使用的预期编译失败测试。包含固定向量的 32 × 255 = 8,160 种单字节替换、16 种本地/传输事件组合、全部短包长度、扩展包、JSON 误投、同标签跨实例、撤权、时钟回退和截止边界。主机全库 debug 与 release 各 111 项，另计 3 项文档测试。

```sh
cargo fmt --check
cargo test --locked --offline --lib preview_wire
cargo test --locked --offline --test preview_wire
cargo test --locked --offline --doc
cargo test --locked --offline --all-targets
cargo test --locked --offline --release
cargo clippy --locked --offline --all-targets -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --locked --offline --no-deps
cargo check --locked --offline --target aarch64-linux-android --tests
cargo build --locked --offline --release --target aarch64-linux-android
out=${CARGO_TARGET_DIR:-target}
rustc --test --emit=obj --crate-name tianxuan_preview_wire_synthetic --edition 2021 --target aarch64-linux-android --extern tianxuan_runtime_core="$out/aarch64-linux-android/release/libtianxuan_runtime_core.rlib" tests/preview_wire.rs -o "$out/preview-wire-aarch64-tests.o"
rustc --test --emit=obj --crate-name tianxuan_runtime_core --edition 2021 --target aarch64-linux-android src/lib.rs -o "$out/preview-wire-aarch64-unit.o"
readelf -h "$out/preview-wire-aarch64-tests.o" "$out/preview-wire-aarch64-unit.o"
nm --demangle "$out/preview-wire-aarch64-tests.o" "$out/preview-wire-aarch64-unit.o"
```

两份测试对象均核对 ELF64、AArch64、REL 和新增的 13 个测试符号。没有链接实际 Android 桥、运行 ARM64 测试、接入 Flutter、构建 APK 或操作设备。
