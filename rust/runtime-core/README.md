# TianXuan runtime-core

本次只实现原生 PTY 读取链的**增量 UTF-8 解码器**，不是 Linux 进程或终端的完整迁移。无第三方 Rust 依赖。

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
| `NativePtySession` 的读取循环 | 原版每条流各自创建一个 8,192 字节解码器，收到实际读取长度后解码，结束时刷新；本提交不替换 JNI、会话、终端净化、就绪判断或输出通道。 |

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
