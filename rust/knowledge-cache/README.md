# 知识库向量缓存：Rust 编解码

这里只移植 [v0.46.0 的单个可空 BLOB 格式](evidence/README.md)，不改变数据库结构。接口不读取密钥或文件，不联网，不接触设备。不会为缓存缺失的片段自动重建向量。

## 接入契约

1. 由宿主提供与传输层完全一致的规范端点（原版 `EmbeddingClient.endpoint(...).toString()`），传入 `EmbeddingCache::from_canonical_endpoint(provider, profile_id, endpoint, model)`。全局配置传 `None`，明确的空 ID 仍是 `Some("")`。保留嵌入模型和提供方的原始大小写、空白和 UTF-8，不使用聊天模型、显示名或凭据。
2. 端点不是未经解析的用户输入。原版将 `https://UNIT.invalid:443/v1/` 加 `embeddings` 解析为 `https://unit.invalid/v1/embeddings`；这里只接收后一种形式。宿主必须完成规范化和基地址同源校验。模块拒绝用户信息、查询串、片段、非 HTTPS（原版本机例外除外）等不合格输入，不实现通用 URL 解析器，也不授权任何传输。
3. `Chunk` 只借用 [六个原字段](evidence/format.json)。正文不能在生成绑定前修剪、重切分或做 Unicode 规范化。输入使用有效 UTF-8，不把非法代理项有损转写后当成相同文档。
4. `decode` 先核实际长度、版本和维度，再核绑定与载荷。仅按真实载荷分配。缺失、旧版、错位、损坏、无效、内存预留失败均返回 `None`。保留原始文本和 BLOB，继续本地检索；没有适用缓存不发送查询。
5. `encode` 只返回待替换字节。配置不合格、非法向量、超出 JVM 长度和内存预留失败分别使用不含原文的错误类型。不能凭成功编码一条片段就更新文档状态。宿主负责授权、逐批复核 `same_space`、维度一致性、完整写回前复核及取消时保留旧值；检索时还要在发送前及排序后复核。校验不是认证，不替代文档归属或权限检查。

这里不含 RootFS 或 PRoot 控制字段。保留文档来源和宿主按 sessionId 与原 workspace 绑定的访问范围；切换 chroot 不应擅自改写这些标识。完整接入、存量数据库升级、Dart FFI、APK 与真机往返仍须单独验收。

## 验证

Rust 1.85.1，锁定依赖。离线运行需已缓存依赖且已安装 `aarch64-linux-android` 标准库。ARM64 命令只检查或生成 Rust 库，不等于已链接或运行 Android 应用。

```sh
cargo fmt --all -- --check
cargo test --locked --offline
cargo test --locked --offline --release
cargo clippy --locked --offline --all-targets -- -D warnings
cargo check --locked --offline --target aarch64-linux-android --lib
cargo build --locked --offline --target aarch64-linux-android --release --lib
node evidence/verify.mjs /path/to/tianxuan-v0.46.0
```

除 [20 条独立基线](evidence/README.md) 外，测试覆盖 225 组身份及片段交叉匹配、全部 6,336 次单比特翻转、792 个短前缀、伪造维度、追加字节、UTF-8 边界和 JVM 整数上限。相同原版 JVM 代码在隔离目录额外执行两组对照，结果固化在 `tests/codec.rs`：

- 按正负两种符号、全部 256 个二进制指数、尾数 0、1、0x400000、0x7fffff 的顺序遍历，第二个分量固定为 1。2,040 条有效封装依次拼接后 SHA-256 为 `2e92dd31f7b2b19a6030dad338f190d73ed807e0b0154673bcbb63cc335d5c59`，另 8 条非有限载荷均拒绝。不是穷举所有 32 位浮点位型。
- 遍历 BMP 中 63,488 个非代理单字符作为模型名，比较构造失败集合（28 个空白字符），覆盖 Kotlin 和 Rust 对 U+0085、U+001C 至 U+001F 的不同默认判定。
