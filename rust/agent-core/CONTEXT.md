# 上下文登记与预算

基线与主 README 一致。这里的模型名称、数值和判断顺序来自 v0.46.0 的离线表，**不代表厂商当前能力**。不查询模型目录，不读取密钥，不联网，也不修改模型档案。

## R25 · 选择上下文窗口

| 上游 | 输入、顺序及边界 |
| --- | --- |
| ModelContextWindows.kt:16–70 | 34 个有序模型规则，保留 label、匹配表达式、tokens 和位置。首个匹配生效，相同数值也不合并规则。仅有 literal 前缀、前缀选项和包含后缀三种形式。Doubao 32k 和 Qwen3 Max 中的通配不跨 JVM 的五类换行字符。 |
| 83–92 | 只取首个逗号之前的内容，按 JVM 空白裁边，转小写，再取最后一个斜线之后和首个冒号之前的文本，重新裁边；空值或全空白视为无模型。 |
| 94–117 | 模型未命中才按 provider 的小写子串依次尝试 13 组、25 个别名。未命中返回 None。resolve_or_default 才使用调用方默认值，未指定时原常量为 128,000，不对该数值裁边。 |
| ProviderClient.kt:911,946,1090–1094 | 两个调用点都在应用全局推理设置前补全缺失窗口。已有非 null 的 contextTokens 不覆盖，即使为 0 或负数。只复现选择规则，不读取模型配置或修改模型对象。 |
| ContextWindowPolicy.kt:28,372–401 | resolve_context_window 按显式声明、模型、厂商的顺序选取。resolve_budget 缺值时才取全局预算，再强制至少 1；clamped_budget 额外限制上界为 2,000,000。不同入口对同一数值的处理不可合并。 |

`ModelWindow` 借用输入 ID。结果保留数值及本地来源（档案、静态模型规则编号及标签、厂商组编号、回落），不回显档案 ID 或用户提供的标识。Rust 使用 Unicode 小写与 JVM 空白规则；未宣称不同系统 Unicode 版本的所有字符映射一致。

```sh
cargo test --locked --offline --lib context::
cargo test --locked --offline --test context
node tools/window-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/model-window.tsv -
```

Rust 1.85.1。固定 4 个 Kotlin blob 和 8 个本地 jar，使用 R20 的离线编译器运行原版选择和预算函数、ContextWindowPolicyTest 中 4 个原测试体。额外访问器只用于获取静态登记、规范化和规则序号，厂商序号从条件相同的副本读取，数值由原函数生成。[逐规则对照与差分摘要](tests/fixtures/model-window.tsv)覆盖 154 个模型输入、59 个厂商输入、全部 34 条模型及 13 组厂商分支。两类输入的笛卡尔积为 9,086，交叉 9 组档案与全局边界共 81,774 组，按顺序对四个入口的结果核对 SHA-256。另有 1 个 Rust 单元及 6 个集成测试。只检查这一固定历史版本，不代替实时运行、实际分词或设备验证。
