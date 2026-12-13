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

## R23 · 多行投影前的文本转换

`message::text` 是离线兼容实现，**不是隐私脱敏器、工具解析器或发送入口**。

| 来源 | 核对行为 |
| --- | --- |
| ContextWindowPolicy.kt:918–953 | 按出现顺序查找 data:image/ 和带双引号的 b64_json。前者以本段最近的有效 Markdown 起点和 HTML img 起点中较晚者为替换起点；未找到时从 data 起。结束时吞掉首个右括号、双引号、单引号、大于号、普通空格、换行、回车或制表符，不含其他空白。 |
| 同上，JSON 分支 | 从键后向前搜索下一个冒号，再找两次双引号，不解释反斜线转义。缺分隔符时丢弃剩余后缀。使用固定占位文字；这不保证剩余内容是有效 JSON。 |
| ProviderClient.kt:1660–1666；session/ApiMessageProjector.kt:100–102,119–121 | 先复用 R14 的 strip_think_tags，再省略图片。若去掉标签后为空，旧投影会回退到原文，**仅含思考标签的原文可能保留**。兼容函数不应单独充当隐私边界。 |
| JsonTextToolCallCodec.kt:94–96；session/ApiMessageProjector.kt:79–82 | encode_call_v0460 仅对名称做 JSON 字符串转义。参数按 JVM 空白裁边，空白回落空对象，其他内容按原文插入，包括无效 JSON。仅编码历史文本，不执行其中任何指令。 |

Rust 对每个已消费片段向前扫描，避免反复扫描全部前缀，使用 UTF-8 字节边界。三个标记共 19 种目标字符；由 JVM 逐个比较所有 65,536 个 Char，确认除 ASCII 大小写外，这个有限字母表还匹配 İ、ı、ſ。此规则不推广到其他 Unicode 字母表。

```sh
cargo test --locked --offline --lib message::text::
cargo test --locked --offline --test message_text
node tools/message-text-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/message-text.tsv -
```

固定 6 个 Kotlin 源码 blob 及 R20 的 8 个本地 jar，运行 ContextWindowPolicyTest 的百万字符图片用例和 ProviderClientThinkTagTest 的 stripThinkTags 测试体，断言由本地函数提供。JVM 夹具为原用例引入 estimateTokens，但本步没有迁移估算器。[差分输入与结果](tests/fixtures/message-text.tsv)另含 46 组文本、9 组编码、10 种片段长度 0 到 4 的全部 11,111 种组合的分长度摘要。Rust 1 项单元和 6 项集成测试，另含 8,192 组连续标记和旧版异常回退。没有图片解码、真实调用、宿主执行或运行路径变更。

## R24 · 多行历史投影

对应 `session/ApiMessageProjector.kt:31–185`。原版主对话 `session/ApiContextAssembler.kt:230–235` 和摘要缓存回放 `compaction/CompactionSummarizer.kt:248–253` 均传入历史列表、调用模式、视觉开关和既存召回后缀。这两处调用点已核对，**本步不运行或替代组装器、压缩器、请求或工具执行器**。

`message::projector::project_v0460` 输出旧 ApiMessage 数据及独立本地来源，按原始输入位置计数，下标从 0 起。每条原始行要么作为投影主体或分组成员被记录，要么有跳过原因。理由、工具名称来源和图片桥可以额外指向同一条输入。来源不含正文、URL、参数、名称或 ID。

| 原路径 | 兼容行为与边界 |
| --- | --- |
| 39–57，预处理 | 所有 ToolResult 的 toolCallId 构成有结果集合，不要求在调用之后，也不以 success、等待审批或延期审批为过滤条件。同 ID 的名称表初始取全历史最后一次出现的调用，JSON_TEXT 依次遍历时再按当前调用覆盖。 |
| 59–67，界面行 | SkillSuggestion、CapabilityEvent、ModelSwitchEvent 不生成任何消息或占位。即使不输出，位于正文和调用之间的此类行仍会中断连续分组。 |
| 53–57、107–108、163–165，用户 | 只按原用户行的 ID 查既存后缀；非空白时以两个换行追加，后缀本身不裁边。不读取新记忆。关闭视觉时只省去用户图片，不改变原行。 |
| 68–113，JSON_TEXT | 有结果的调用逐项编码为历史 assistant 文本；无结果则记录省略。正文按 R23 转换，推理字段置空。工具结果投影为含名称、成功或失败标签和原文的 user 行，找不到名称时回落“工具”。本地来源始终是 ToolResult 而非 User。 |
| 114–149，NATIVE 和 DISABLED | 单独遇到无结果调用时只跳过该行。其余 assistant 正文或有结果调用起始，合并紧接着的所有调用，只输出有结果的调用。无调用则不传推理；有调用时先取正文的非 null 推理，否则取该范围首个非 null 调用推理，空串和范围内未输出调用的推理也可能入选。没有正文的组不合成正文。 |
| 150–161、176–184，结果与图片 | 非文本模式保留 tool 和对应 ID。所有模式只有在 imageDataUrl 非 null、结果成功且开启视觉时才紧跟一条图片 user 行，空字符串在原版仍属于非 null。来源标为 ToolImage，既不读取图片，也不把它视为用户指令。 |

**不能将历史状态当作运行权限。** DISABLED 下采用与 NATIVE 相同的旧历史形状不代表允许新工具。结果集合的成员资格也不是执行成功、审批有效或允许重放的证明。此投影保持原版输出，包括 R23 的原文回退；未自动串接 R20 / R21，未发送任何消息。

```sh
cargo test --locked --offline --test message projector::
node tools/projector-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/projector.tsv -
```

固定 11 份不同的 Kotlin 源码 blob 和 8 个本地 jar；隔离编译原投影、字段与文本依赖，使用本地断言运行原 ApiMessageProjectorTest 的全部 3 个测试体。[差分记录](tests/fixtures/projector.tsv)包含 22 种输入元素、召回映射及 12 组历史 × 3 模式 × 2 个视觉状态的 72 组完整输出。首 10 种输入元素的长度 0–4 全排列（允许重复）在每种模式与视觉状态下逐一运行，共 66,666 个有界用例；30 个分组的全字段 SHA-256 相同。7 个 Rust 测试同时检查每条输入的来源归属、跳过和多行边界。
