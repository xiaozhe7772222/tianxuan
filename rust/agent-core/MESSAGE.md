# 历史消息与投影

基线与主 README 相同。Rust 1.85.1。这里是纯内存 DTO 与字段投影，不是持久化编解码器或模型调用入口。工具返回值、历史角色、文件引用、审批标记和模型文字都不具备宿主权限。

## R22 · HarnessMessage 和单行映射

对应 `HarnessMessage.kt:7–195`、`HarnessApiMapper.kt:1–109` 及 `ProviderClient.kt:728–743,807–811`。原有 31 种 HarnessTool 复用 R6。所有消息共有 id: String 和 createdAt: Long，分别保留为 id 和 created_at: i64；不生成或修正值。下表的字段数按各变体的构造参数计算，含两项公共字段。原名、类型、可空性、默认表达式和序号按 [固定字段表](tests/fixtures/harness-message.tsv) 逐项校验。字段名用 snake_case；Int 对应 i32，Long 对应 i64，可空对应 Option，列表保留次序和重复项。

| 原类 / serialType | 其他字段和默认值 | 单行映射 |
| --- | --- | --- |
| SkillSuggestion / skill_suggestion，10 项 | action、skillName、description、systemPrompt 必填；triggerCommand、targetSkillId 默认 null；reason 默认空串，status 默认 pending。 | 仅空 system 占位；不输出建议、提示词或触发命令。 |
| CapabilityEvent / capability_event，5 项 | kind 取 SKILL 或 MCP；name 必填，details 默认空串。 | 仅空 system 占位。 |
| ModelSwitchEvent / model_switch，9 项 | fromLabel 默认空串；toLabel 必填；fromContextTokens 默认 null；toContextTokens 必填；compacted 默认 false，foldedMessageCount 默认 0，compactionPending 默认 false。 | 仅空 system 占位。 |
| UserMessage / user，4 项 | text 必填，imageUrls 默认空列表。 | user 的正文和图片引用，单行映射不做视觉开关过滤。 |
| AssistantText / assistant，12 项 | text 必填；reasoning、totalMs、modelId、providerId、promptTokens、completionTokens、cachedTokens、reasoningMs 默认 null；knowledgeSources 默认空列表。 | assistant 的正文和 reasoning_content；统计、模型身份和本地知识引用均不进入投影。 |
| ToolCall / tool_call，6 项 | tool 和 args 必填；reasoning、rawToolName 默认 null。 | assistant 的空正文、推理和一项 function 调用。原始名称仅在 null 时回落到规范名称，空串照传。 |
| ToolResult / tool_result，12 项 | toolCallId、success、output 必填；durationMs、approvalRequestId、imageDataUrl 默认 null；awaitingApproval、approvalDeferred 默认 false；imageAttachments、metadata 默认空。 | tool 只传 output 与 tool_call_id。成功、等待审批、延迟审批、审批 ID、用时、附件、元数据与图片直通载荷不进入单行输出。 |

**两层不要混用。** `to_api_message_v0460` 复现旧单行函数；三个 UI 事件的空 system 占位不是系统指令。`ui_only` 用于区分这三类事件。最终历史投影需要跳过它们，而不是向模型发送空占位。多行分组、视觉桥、工具结果邻接审查及历史回放均不在单行函数内。

- `ToolImageRef.kt:11–19`：id、uri 必填；mime 默认 image/png；width、height 默认 0；caption 默认空串。不解析、不打开 URI。
- `knowledge/KnowledgeTurn.kt:12–19`：复用 R14 的 KnowledgeCitation，包含必填的 docId、name、source、chunkIndex 和 excerpt。仅本地证据。
- metadata 是仅含字符串的有序映射，覆盖不移动首次插入位置；相等不依赖插入顺序。输出的 3 种 Api DTO 共 11 个字段沿用 [R20](PROVIDER.md)。
- `ToolArguments::from_kotlin_object` 输入必须已是 Kotlin JsonObject.toString() 的文本。仅核查单个 JSON 对象外壳和无外层空白，保留其原始键序、数字词法及转义，不转换任意原始 JSON 为 Kotlin 格式，不验证参数模式，不替代 R8 的原文绑定。Rust String 不表示孤立的 UTF-16 代理项。
- 旧版 `apiName(MCP)` 返回 mcp，但按 mcp 反查仍为 BASE。保留此非对称结果，不能把回落值视为执行许可。

### 验证

```sh
cargo test --locked --offline --test message
node tools/message-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/harness-message.tsv -
node tools/transcript-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/transcript.tsv -
```

固定 6 个 Kotlin 源码 blob 和 8 个本地 jar；Node 24.24.0、OpenJDK 21、Gradle 9.5.0 的 lib 目录，Kotlin 编译器 2.3.20。临时合并源码时仅对跨包 DTO 引用缩短包名，使用本地断言运行 HarnessApiMapperTest 的 5 个原测试体，不启动 JUnit 或 Gradle。按原构造参数顺序输出 7 类消息的 58 个字段、2 个嵌套类型的 11 个字段及 3 个目标 DTO 的 11 个字段。6 个 Rust 测试比较 16 份合成消息的原值与映射结果、31 个名称及反查、局部信息隔离、参数字面量和有序元数据。没有运行 Room、Android、真实模型或工具。
