# TianXuan runtime-core

本目录已包含原生 PTY 的增量 UTF-8 解码、受控提示语约定、终端文本净化、就绪判定、内部 PTY 读流编排和有界文本缓冲区，不是 Linux 进程或终端的完整迁移。无第三方 Rust 依赖。

## 版本与逐项对应

原版：[v0.46.0 / 4fd6a503](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)。以下均以 `runtime/src/` 为前缀；核对过 Git 对象与源文件内容：

| 文件 | Git blob |
| --- | --- |
| `main/java/top/wkbin/tianxuan/runtime/pty/IncrementalUtf8Decoder.kt` | `acd32bc9a45b60c1267c9b83ee88973b477dea40` |
| `test/java/top/wkbin/tianxuan/runtime/pty/IncrementalUtf8DecoderTest.kt` | `f151fa5ffa75789320aa370256cd7e095e8d1cd0` |
| `main/java/top/wkbin/tianxuan/runtime/pty/NativePtySession.kt` | `f0bb57d7b3f9633ffa8246ea71892d3ff4e03b00` |

| 原字段或操作 | Rust 行为 |
| --- | --- |
| `maxChunkBytes`、`MAX_UTF8_SEQUENCE_BYTES` | `new(max_chunk_bytes)` 限制为非负大小，容量为传入值加 4，拒绝超过 Android Int 上限的容量。实际按需分配。 |
| `bytes` 的 put / flip / compact | 仅接受 `input[..length]`；检查传入长度和剩余容量，保留最多 3 个未完成字节。错误不会丢弃上次残留。 |
| `decoder` 的 UTF-8 / REPLACE | 完整字符立即发出，非法单元替换为 U+FFFD。特别处理 UTF-8 编码的代理项：按 OpenJDK NIO 一次替换，不能直接使用 Rust 的整块有损转换。 |
| `decode(input, length)` / `chars` | 返回 Rust `String`。保留 NUL、换行及终端控制序列；不把 8,192 字节复用缓冲区未读的后半段当输入。 |
| `finish()` / flush / clear | 空尾返回空串；残缺尾部只发出一个替换字符。重复结束或结束后输入返回 `AlreadyFinished`。原 JVM 非法调用对应状态异常，Rust 改用显式错误。 |
| `NativePtySession` 的读取循环 | 原版每条流各自创建一个 8,192 字节解码器，收到实际读取长度后解码，结束时刷新；解码器不替换 JNI、会话、终端净化、就绪判断或输出通道。 |

## 验证

在此目录使用 Rust 1.85.1 执行：

```sh
cargo fmt --check
cargo test --offline
cargo clippy --offline --all-targets -- -D warnings
cargo build --release --offline
```

`tests/pty_utf8.rs` 包含 Kotlin 原有三项测试的逐例移植（中文跨块、四字节 emoji 的全部切分点和不完整尾部），以及容量、状态、畸形输入、控制字符、8 KiB 读取边界、全部 1,112,064 个 Unicode 标量逐字节输入和 65,536 种双字节组合的分块检查。

额外主机对照：用 OpenJDK 21 的 `StandardCharsets.UTF_8.newDecoder()`，两种错误处理均设为 `REPLACE`，按原 Kotlin 的缓冲区与结束顺序执行。每次只送一个字节，逐次比较产生的 UTF-16 单元和末尾刷新结果：

- 所有长度 1 至 3 的字节串：16,843,008 个序列，67,305,984 次输出对照。
- 每个合法的四字节 UTF-8 三字节前缀，后接 0x00 至 0xFF：4,194,304 个序列，20,971,520 次输出对照。

上述两组对照均未发现差异。该对照使用单独的主机验证程序，不是所有四字节组合或任意长度分块的穷举，也不等同于 Android 系统解码器或实体平板验证。未将 Java 加入本 crate 的构建或运行依赖。

## 提示语和终端文本净化

同一版本 `runtime/src/main/java/top/wkbin/tianxuan/runtime/pty/` 下，`PromptMarker.kt` 的 Git blob 为 `404df348d8174d7856b35404e58f9c62a074b24b`，`TerminalSanitizer.kt` 为 `48ff8110d30f7b992c882cc54d7cc72839d2685e`。已核对文件内容与 Git 对象；本版 `runtime/src/test/.../pty/` 只有解码器测试，净化测试是本次新写的。

| 原字段或操作 | Rust 行为 |
| --- | --- |
| `PROMPT_MARKER_PREFIX`、`CONTROLLED_PROMPT`、`BASH_PS1`、`BASH_PROMPT_COMMAND` | 保留 OSC 前缀、带末尾空格的受控提示语、PS1 和命令字面值。 |
| `controlledShellEnv(sessionId)` | 按原顺序提供 TERM、PAGER、GIT_PAGER、TIANXUAN_SHELL、TIANXUAN_SESSION_ID、PS1、PROMPT_COMMAND、BASH_SILENCE_DEPRECATION_WARNING 八项覆盖。会话 ID 仅是环境值。 |
| `pending`、`maxPendingBytes` | 仅保留未完成的转义序列，按 UTF-8 字节数计，默认 8192。完整控制序列不计入跨块预算。 |
| `discardMode`、`discardOscEscape` | 超限后跳过 OSC 到 BEL 或 ST，或跳过 CSI 到 0x40–0x7E 的终止字节。 |
| `trailingCarriageReturn`、`normalizeTerminalText` | CRLF 和单 CR 变为 LF，删除 BEL。块末 CR 留待下块或 flush。 |
| `trackingPromptTail`、`SanitizedChunk(text, prompt, promptTail)` | 文本去除 CSI、OSC、短转义；当前块若见提示标记则 prompt 为真。最后一个标记后的原始可打印尾部单独返回，区分空串与尚未跟踪。 |
| `push`、`flush` | 逐块消费，刷新时丢弃未完成转义、补齐末尾 CR，并清除追踪及丢弃状态。 |

两处边界处理明确不同于原版：若缓冲区恰在 ST 的 ESC 处超限，Rust 保留这一位状态，跨空块后仍能识别下一块开头的反斜杠，避免丢失后续正常输出。若短转义后是补充平面字符，原逻辑只吞掉一个 UTF-16 单元，Rust 将剩下的孤立低代理项转成 U+FFFD，不生成非法字符串。两处都有回归测试。

`tests/pty_sanitizer.rs` 检查上述字段以及从 UTF-8 字节流到提示语的全部切分点。该链路面向旧版内部 PTY 的行文本，不是面向用户的完整 VT 模拟器，也不授权命令执行。协议标记可以出现在任意普通输出中，不能用作信任凭据。

## PTY 就绪判定

原版同目录 `PtyReadinessTracker.kt` 的 Git blob 为 `70f19aaf594f0f582c20bf7f1887fb61c8cdef61`。完整核对后移植至 `src/pty/readiness.rs`。时钟由调用方显式传入毫秒值，不实际休眠或访问其他进程。

| 原字段或操作 | Rust 行为 |
| --- | --- |
| `ReadinessConfig` | 轮询间隔 50、精确探测等待 150、空闲静默 3000、前台交接宽限 500、提示语尾部宽限 0、保留超时参数 30000；均为有符号 64 位毫秒。 |
| `promptSeen`、`promptTextSeen`、`promptTail` | 收到标记后开始累积，只有完整匹配受控提示语才成立。按 UTF-16 单元限制尾部长度，过长变为带 NUL 的哨兵，不保存原长文本。 |
| `shellPgid`、`ForegroundState` | 标记后首次获得前台状态时记录进程组；PGID 与等待输入的布尔值分别判断。 |
| `lastOutputAt`、`operationStartTime`、`initializing` | 标记或重置更新前者，普通输出不会更新时间；操作计时单独重置。初始化时，探测和降级判定还要求已有回滚输出。 |
| `trackingPromptTail` | 原追踪器声明了未读写的私有字段；真正的跨块开关由净化器持有。Rust 只保留产生可观察行为的净化器状态。 |
| `reset`、`resetOperationTimer`、`setInitializing`、`snapshot` | 重置提示证据不清除 shell PGID、初始化标记或操作时间；诊断快照复制全部六个原字段。 |
| `onData`、`poll`、`SessionStatus`、`WaitReason` | 退出优先；然后依次判定提示语与前台匹配、明确等待输入、降级推断；否则返回空。保持超时枚举和配置，但原 `poll` 没有返回超时的分支。 |

保留的是源码中的判定条件，不是把注释当作实现。特别是原版降级路径不要求前台 PGID，且原生会话的 `readinessState()` 传入的是空前台状态。推断空闲并不能证明进程已停、操作完成或允许输入；不能据此执行或重试副作用。测试在 `tests/pty_readiness.rs`，未声称 Android 前台进程探测已接通。

## 内部原生 PTY 文本读取

`NativePtyTextReader` 将以上三个有状态组件放在同一流内。新增核对 `runtime/src/main/java/top/wkbin/tianxuan/runtime/shell/LinuxSession.kt`（Git blob `712a5370b2edc6d8e6f45884e4811dd5e91f451b`）的输出类型和 `pty/NativePtySession.kt` 的读循环。它不接管文件描述符，也不启动任何进程。

| 原字段或操作 | Rust 对应与边界 |
| --- | --- |
| `TerminalOutput.stream`、`TerminalOutput.text`、`TerminalStream` | 保留 STDOUT / STDERR / SYSTEM 三种标签，原生读取路径只输出 STDOUT。调试格式仅含流名和文本长度。 |
| `buffer`、`readFd`、`utf8Decoder` | 每次最多 8192 字节；负数按原读循环结束，零不产生事件，正数只处理报告的前缀。宿主若已确定 EOF，直接调用 finish，不要对零字节返回忙等。 |
| `sanitizer`、`readinessTracker`、`outputChannel` | 先解码再净化，再把包括纯标记的块交给追踪器。空文本不产生输出事件。保留 1024 帧的原始容量常量，实际队列及背压由宿主实现。 |
| `readinessState`、`resetReadiness` | 无前台探测并假定已有回滚输出；由调用方传入会话状态。输出流结束不等于进程已退出。 |
| `decodeUtf8End`、读循环退出 | 明确区分暂无输出与 EOF。EOF 至多返回一次尾部输出；原版只刷新 UTF-8，这里还会先刷新净化器的待处理 CR，避免末尾换行丢失。 |

`tests/pty_native_text.rs` 验证联合链路，包括对中文、emoji、CRLF、CSI、OSC、提示语的混合输入枚举全部两个切分点。这里只移植读流，不声称移植 `LinuxSession` 的启动、写入、调整窗口、打断、关闭及回收。兼容后端的 `ProcessLinuxSession` 保留 ANSI；面向用户的 Termux 也需要真实 VT 序列；二者不能使用此净化路径替换。

## 有界文本缓冲区

完整核对 `pty/BoundedTextBuffer.kt`（Git blob `0201240d7deff001dc0fbfdc67f4e8675a0ccde6`）。该类独立使用，不擅自把队列输出、回滚文本和 VT 屏幕合并成同一个缓冲区。

| 原字段或操作 | Rust 对应与边界 |
| --- | --- |
| `maxBytes`、`maxLines` | 默认 4 MiB、10,000 逻辑行，允许无行数限制。换行后的空行也占一行，因此换行计数达到行上限时即从头驱逐。 |
| `TextChunk.text/start/next`、`head/tail` | 双端队列维护顺序。每个块记录有效起始字节及 UTF-16 单元计数；非首块的尾部仍按 4096 UTF-16 单元合并。 |
| `bytes`、`newlines`、`lastCodeUnit`、`advance` | 用实际 UTF-8 长度和 LF 计数，按完整 Unicode 标量淘汰。Rust 字符串不允许单独输入 UTF-16 代理半部，跨字节读的残片由解码器处理，因此不再保存上一半代理项。 |
| `append`、`dropped/truncated`、`isEmpty` | 从前端淘汰超限文本，截断标志保留到消费。单次巨大输入先定位可保留的合法 UTF-8 后缀再复制，避免整块临时复制。 |
| `snapshot`、`consume` | 均按顺序返回文本及是否截断；只有 consume 清空内容、计数和截断标志。 |

`tests/pty_bounded_text.rs` 覆盖默认上限、超长输入、跨块小片段、重复读取、清空、空行及 UTF-8 边界。还将六种输入符号组成的所有四片段序列，在 17 种字节上限和 5 种行数设置下，每次追加后与直接搜索最大合法后缀的独立实现比对。

## PTY 生命周期状态模型

纯 Rust 的 `pty::lifecycle` 将启动预检、分代 I/O、关闭、回收与资源清理拆为独立确认步骤，不执行宿主操作。详见[逐字段与源码对应](PTY_LIFECYCLE.zh-CN.md)。

## 已注册 chroot 的只读元数据

`chroot_probe` 仅核对已授权的登记身份和发行版 ID，不推断执行、架构、挂载或工作区可写性。详见[开发者健康检查的字段映射与信任边界](REGISTERED_CHROOT_READ.zh-CN.md)。

## 已登记 chroot 的非交互请求

`read_only_request` 只比较受限请求与独立观测，不产生授权或启动命令。详见[旧版分流点、字段、合成测试与设备证据边界](READ_ONLY_REQUEST.zh-CN.md)。

## 普通应用预览的运行报告

`preview_report` 只处理可信宿主已确认的普通应用路径和本轮示例文件事件。旧回包、过期、重启或撤权不能沿用先前结果。没有接入预览、文件系统、权限或设备。详见[来源、字段与时序约束](PREVIEW_REPORT.zh-CN.md)。

## 只读报告封包

`preview_wire` 用 32 字节固定格式核对普通应用报告的传输结果。输入字节不能生成报告或赋权。详见[现有桥边界、版本、字段与回包核验](PREVIEW_WIRE.zh-CN.md)。未变更 Android ABI 或接入应用。

## 已登记运行时目录的目标替换保护

`registered_target` 只比较宿主提供的登记、持有对象、当前目标、文件版本与生命周期。没有文件访问，不生成权限或运行结论。详见[目标替换与回调失效约定](REGISTERED_TARGET.zh-CN.md)。

## 已登记发行版标识的限时回执

`chroot_probe::gated_receipt` 复用 ID 解析、v1 编码与目标一致性检查，只有独立复核仍有效才能取出回执。没有真实宿主接入。详见[回调、期限与 17 种结果分流](GATED_RECEIPT.zh-CN.md)。

## 已登记发行版标识的只读句柄适配器

Linux/Android 的 `chroot_probe::registered_reader` 只借用可信宿主预选、已打开的只读句柄；在读取前后和每次出示时核对当前入口、来源、授权轮次与时间。来源不明则不返回回执。详见[字段与合成句柄验证](REGISTERED_HOST_ADAPTER.zh-CN.md)。没有接入预览或设备。
