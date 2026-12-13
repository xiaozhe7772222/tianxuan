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

## R26 · UTF-16 输入估算与输出预算

只复现 `ContextWindowPolicy.kt` 的旧版估算，不是实际分词、用量、计费或发送许可。窗口声明沿用 R25。

| 源位置 | 字段与计算 |
| --- | --- |
| 283–299 | 空串或全 JVM 空白返回 0。否则逐 UTF-16 单元按顺序判断：2E80–9FFF、AC00–D7AF、FF00–FFEF 为 CJK；其他空白跳过；其余 JVM 字母和十进制数字进字母桶；剩余归标点。三个计数分别除以 1.8、2.5、2.8，按原顺序相加，全部用 f32，截断取整，最少 1。补充平面字符按两个代理单元计数。 |
| 88、321–335 | 独立工具定义估算小于 0 时按 0，整批只加一次。每条消息固定 4，再加正文、推理、图片、各调用的名称、参数及每项调用固定 4。role、type、各 ID 不计。普通图片引用每张 1,600；不裁边、不区分大小写的 data:image/ 则取 1,600 和 UTF-16 长度整除 3 的较大者。未解码或读取图片。 |
| 338–339 | 正的显式输出值优先，否则取传入的供应商默认值，最低 1。 |
| 346–361 | 显式窗口非 null 时覆盖自动解析。窗口缺失或非正时，直接返回请求值，**不估输入**。正值上限 2,000,000；窗口减输入估算后最低保留 1，实际输出为该余量与请求值的较小者。 |
| ProviderClient.kt:395–420、1118–1119；ResponsesApi.kt:355–377；AnthropicApi.kt:405–425,642 | Chat 取 effectiveMessages，另外两种取 messages，三个传入的默认值均为 8,192。仅 Native 且非纯聊天时单独计工具 schema。此处只接受前一步计算好的 schema 数值，不创建任何请求。 |

`Estimate` 与 `OutputBudget` 额外报告算术回绕。兼容分支仍按 Kotlin Int 运算，在合成的极限值下可能为负，不能将这种结果当作安全边界。单条文本长度在 JVM String 的可表示范围内。字符分类取固定 OpenJDK 21 的 Char.isLetterOrDigit，生成 401 个连续范围；没有推定所有 Android 版本使用相同 Unicode 数据。

```sh
cargo test --locked --offline --test tokens
node tools/token-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/tokens.tsv -
```

固定 6 个 Kotlin blob 与 8 个本地 jar。运行旧版 CJK 全角标点测试体；脚本同时校验 [字符表](src/context/jvm_letters.rs)，传入 --rust-table 可单独重建。[差分记录](tests/fixtures/tokens.tsv)包括每个 UTF-16 单元重复 36 次和末尾追加 z 的两种场景，共 131,072 次 JVM 与 Rust 计数的顺序摘要；另测 105 个文本输入、11 个消息输入，以及 5 组消息 × 5 种 schema 数值 × 12 种窗口 × 7 种配置 × 4 种默认值，共 8,400 组输出预算。Rust 1.85.1，8 个测试。未调用厂商服务、工具、实时限额或设备。

## R27 · 独立工具定义预算核对

仅计数，不注册任何工具、不建立权限、不运行定义中的内容。静态原文不进入 Rust 库、已提交测试表或报告。

| 固定源码 | 核对内容 |
| --- | --- |
| ProviderClient.kt:813–824,1388–1607 | ApiToolDefinition.type 默认 function；function 内的 name、description 和 parameters 必填。计数在两个数据类上进行，不推断工具权限。 |
| A2uiSurfaceContract.kt:12–43；prompt/PromptRouter.kt:17–27,100–110 | 原列表的界面定义与规则选择定义来自这两处。本步只编译静态常量和枚举，不实例化路由器、不读取提示词资产、不渲染界面。 |
| ContextWindowPolicy.kt:18,283–313 | 每个定义单独估算名称、描述和原 JsonObject.toString() 的参数文本，再加固定 4。type 不单独计费，名称重复也不去重。空列表为 0，保持 Int 回绕诊断。 |
| ProviderClient.kt:395–400；ResponsesApi.kt:356–361；AnthropicApi.kt:406–411 | 三处计数分支均为非纯聊天且 NATIVE 时独立计入。JSON_TEXT 的描述可能已在消息文本中计入，此处的 0 不代表总成本为 0。 |
| ContextWindowPolicyTest.kt:872–882 | 运行原工具定义预留断言体。原注释写 6,676；此版本的 25 项在 OpenJDK 21、Kotlin 2.3.20 实测为 **6,513**。保留预留常量 **6,700**，余量 187，不以该结果下调窗口。 |

[只读核对表](tests/fixtures/tool-schema-audit.tsv)保留固定公开名称、顺序、三个字段估算、单项合计、单项与整批 SHA-256 和 18 组计数分支，无原始描述、参数正文或资产路径。固定 7 个 Kotlin blob 和 8 个本地 jar。三处原条件使用仅含 pureChatMode 与 toolCallMode 的测试对象。Rust 1.85.1，6 个集成测试；另以开发示例逐项核对真实静态定义。此示例只读标准输入，限定 128 KiB 并在解析前检查整批固定摘要，不接受任意目录。拒绝时不回显输入。

```sh
set -o pipefail
cargo test --locked --offline --test schema
node tools/schema-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/tool-schema-audit.tsv -
node tools/schema-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" --catalog | cargo run --locked --offline --quiet --example schema_audit | diff -u tests/fixtures/tool-schema-audit.tsv -
```

第二条生成的是 JVM 只读报告；最后一条把同一批原字段仅经管道传到校验示例，并对照 Rust 结果。不要把 --catalog 的原始流保存为归档、日志或运行时工具表。没有真实请求、后台任务、设备或工具执行。

## R28 · 历史保留策略与折叠触发线

只计算数值，不切割历史、不执行摘要、不接入 UI。源文件 `ContextWindowPolicy.kt`。

| 位置 | 规则 |
| --- | --- |
| 43–63 | Retention 只有 Ratio 和 Tokens 两种形式。前者将百分比钳制到 10–100，近期上限为 0；后者比例固定 100，近期上限不低于 0。默认 Ratio(100)。 |
| 9、18、99–117 | 预算非正直接返回 0。其他情况先按 Long 乘安全比例再整除 100；顺次扣除非负 systemTokens、输出预留、非负 schema 预留。输出缺省为 8,192，显式 0 或负数照传。引擎使用原始有符号结果，不能擅自把负线提高到 0；预览可另作显示限制。 |
| 126–127 | 纯聊天或禁用工具预留 0，否则 6,700。JSON_TEXT 与 NATIVE 在折叠时都预留；这与 R27 的独立请求计数不同，文本内联没有单独加费，但仍需要保留空间。 |
| 363–366、403–415 | 纯聊天只取 summaryTokens。其余将系统 576、规则 1,400、未禁用工具时的子智能体 1,100 与 skillTokens、mcpTokens、summaryTokens 原值相加。常量 DEFAULT_NATIVE_TOOL_TOKENS 为 3,600，但此处不加它或第二次扣 schema。 |

已核对 `session/SessionModelSwitcher.kt:94–112`、`session/ApiContextAssembler.kt:71–76` 与 `HarnessProviderRunner.kt:419–422` 的传参位置。模型切换取档案状态和摘要估算，组装与网络异常折叠分别按调用模式判断。未启动这些调用方。阈值扣减与预留相加保持 JVM Int 回绕并另标诊断，不将异常值视为安全预算。

```sh
cargo test --locked --offline --test folding
node tools/folding-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/folding.tsv -
```

检查 7 个固定 Kotlin blob、8 个本地 jar，隔离运行 7 个原测试体。6 个 Rust 测试覆盖默认值、两种保留策略各 9 个有符号输入、4 组模式共 2,916 个提示预留组合，以及 12 个窗口 × 11 个比例 × 6 个系统值 × 8 个输出值 × 6 个 schema 值的 38,016 条触发线。[逐组 JVM 摘要](tests/fixtures/folding.tsv)按原枚举顺序核对。

## R29 · 历史保留起点，不改写历史

`ContextWindowPolicy.kt` 的两个 `computeKeepFromIndex` 重载均已对照。`Boundary.keep_from` 是旧返回值；其余是本地数值诊断，既不发起摘要，也不授权发送、执行、删除或写入。`path` 记录收紧之前的路径，`cap_tightened` 另报近期上限是否真的改变切点。

| 源行 | 输入与分支 |
| --- | --- |
| 64–82、501–542、617–628 | 上层 Retention 覆盖比例和近期上限，底层可以同时传两者。0/1 条直接保留。非正预算、非正折叠线不计消息成本：从最后用户（无用户则最后消息）出发，最小保留先对齐一次，调用方再对齐一次。 |
| 589–599、918–953 | 用户正文加每图 1,600；助手仅省略生成图二进制，不去 think 标签，再加 reasoning；工具调用只算原参数 JSON 与 reasoning；结果只算 output；3 类 UI 行为零。没有 API 消息固定开销。 |
| 543–564、606–615、884–891 | 从新到旧首次严格超线时，候选不晚于倒数第二条；优先寻找它之后（含）的用户，再找之前的用户。若仍超线，尝试向前找 user/assistant/tool_call 切点，只采纳正索引。全部可容纳时直接为 0。 |
| 570–587 | 已触发且保留起点、近期上限都为正才考虑再次收紧。按近期上限扫描，轮内对齐后至少为 1，与现有起点取较大者；超过预算线则放弃这次收紧。 |
| 898–912 | 结果按 toolCallId 匹配整个输入里最后一个同 ID 调用，切点向前闭包直至稳定；缺失不回拉，重复 ID 甚至可以命中结果之后的调用。因此旧索引并非协议有效性保证。 |

Rust 对已访问的后缀估算复用，调用 ID 只索引一次，闭包倒扫新增暴露的结果；保留旧 Int 回绕并另标诊断。原策略仍可能留下超预算的最小单元或长消息，近期上限不是硬约束。没有截断正文、重排、消费或派发工具；本步还不处理旧工具结果压缩、请求体字节数或实际请求组装。

```sh
cargo test --locked --offline --test boundary
node tools/boundary-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/boundary.tsv -
```

校验 11 个不同 Kotlin blob 与 8 个本地 jar，用隔离断言执行 14 个原测试体。7 项 Rust 测试对照 [223 行 JVM 夹具](tests/fixtures/boundary.tsv)：13 项成本、16 组短序列摘要、192 个显式索引、2 个百轮上限结果。短序列按前 8 条合成消息重复有序排列，长度 0–4，每组 4,681 条，16 组共 74,896 个保留决定；不是任意输入或整机的穷举证明。另核对单轮切分、同 ID、连锁回拉和预留算术回绕。

## R30 · 旧工具结果的纯文本压缩

`ContextWindowPolicy.kt:134–204`。所有输入均为内存中的不可信数据，`path` 只作文字线索，不解析文件、发起操作或授权。阈值和短分支保留数都是 UTF-16 码元。直接调用 `compact_tool_output_v0460` 始终添加成功/失败标题和换行，**不自行检查阈值**；`compact_threshold_for_v0460` 供上层另行决定何时压缩。

| 工具名（JVM trim 后转小写） | 阈值 | 进入按行压缩时 | 不按行时 |
| --- | ---: | --- | --- |
| read | 800 | 超过 12 行取前 6 后 4，标行数与可选文件线索 | 前 600 |
| write / edit | 200 | 不按行 | 前 160 加省略号和文件操作提示 |
| process | 300 | 超过 8 行取前 4 后 2，标项数 | 前 300 |
| base / download | 400 | 超过 10 行取前 4 后 4，标省略行数 | 前 500 |
| 其余、空白、缺失 | 240 | 超过 6 行取前 3 后 2，标略去日志行数 | 前 180 加自动压缩提示 |

CR、LF、CRLF 分行，末尾空行也计入；长分支用 LF 重接，短分支保留原分隔符。先计行再遍历，不为省略的大量中间行建立向量。`read` 的长分支只看 `path`：字符串按 JSON 转义还原，布尔和数字保留原字面量，缺少、null、对象和数组不加线索。输出为原始 `Vec<u16>`，包括切断 emoji 遗留的单个高代理码元；不可用有损转换去判定等价。长分支可保留整条超长行，短分支也可能因标题而变长。压缩不是脱敏或硬限制。

已核对旧轮次路径 `ContextWindowPolicy.kt:248–256`、摘要路径 `:966–973` 及子代理 `subagent/SubagentLaneContracts.kt:319–323` 的调用点；本步未启用这些调用方，不实现历史回读、发送、重试或工具执行。

```sh
cargo test --locked --offline --test compact
node tools/compact-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/compact.tsv -
```

锁定 5 个 Kotlin blob、8 个本地 jar，隔离运行原测试体 `compactsLongToolOutputWithHeadAndTail`。7 项 Rust 测试对照 [JVM 夹具](tests/fixtures/compact.tsv)：15 名称 × 12 参数 × 51 输出 × 2 状态共 18,360 个合成结果，按 UTF-16 单位数和逐码元大端字节计算组摘要，另逐码元复验 41 条显式结果。覆盖转义、指数、空路径、混合换行、临界行数、前缀边界及孤立代理，不含真实文件或历史。

## R31 · 旧轮次保护与只读用量投影

`ContextWindowPolicy.kt:214、232–259、271–280`。`project_for_usage_v0460` 接收调用方已选好的消息切片；关闭时不建索引、直接借用。打开时先按 `ToolCall.id` 收集工具名与参数，重复 ID 取最后一条，`rawToolName` 只有 null 才用 `HarnessApiMapper.apiName` 回落，空串仍为原名。低层 `truncate_stale_tool_results_v0460` 接受调用方显式索引，不自行补全缺项。

1. 取最后 `max(0, keepRecentResults)` 条结果（默认 4），再按**结果自身 ID**去重。与最后用户之后全部结果 ID 取并集。没有用户时全部受保护；重复 ID 也保护更早的同 ID 结果。
2. 仅旧的、未受保护的 ToolResult 才按 `toolCallId` 查详情，缺失按通用类。只有原输出 UTF-16 长度严格大于 R30 阈值才处理，与预算线是否触发无关。按原成功标志格式化，再追加含原消息 ID 的 `history_read` 文字。原文不转义 ID 中的引号或换行，不能将该文字解析成操作、授权或安全日志。
3. `Projection` 始终借用原切片，仅按顺序保存被替换行索引与确切 UTF-16 码元。无变更时没有正文拷贝。原有 12 个结果字段都留在原记录，投影只覆盖输出，不抹除或改变状态、审批、附件及元数据。`tokens_at_v0460` 直接按替换码元估算；未替换行沿用 R29。未回读、落库、重排、生成摘要或请求任何服务。

已核对 `session/ApiContextAssembler.kt:152–173、193–198、250–253`：旧轮次投影在预算判定之前，若摘要后从原始记录取保留区需再次投影。`feature/chat/.../ChatViewModel.kt:642–653` 优先采用已有压缩投影的消息，缺失才用当前 UI 转写。这里不读会话库，不选择用户历史、不驱动摘要，不把面板估算等同真实用量。

```sh
cargo test --locked --offline --test stale
node tools/stale-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/stale.tsv -
```

锁定 11 个 Kotlin blob、8 个本地 jar，执行 3 个隔离原测试体。7 项 Rust 测试对照 [JVM 夹具](tests/fixtures/stale.tsv)：25 个合成 DTO、10 组策略（启用/禁用、不同保留数、空表、外部显式表）× 4,681 个长度 0–4 的有序输入，另有 160 条较长组合。每组摘要包括原列表是否复用、条数、替换行号、UTF-16 码元数和逐码元大端字节；原端还断言改变的行只有输出不同。覆盖同 ID、缺失调用、未来重复调用、空白原名、阈值等号、当前轮、非用户行、孤立代理和异常 ID。仅使用合成记录。

## R32 · 旧结果投影先于保留边界

将 R31 的只读输出覆盖层接入 R29 的后缀估算，原始入口继续使用同一套轮次对齐、调用配对、近期上限和回绕诊断。`pre_fold::plan_v0460` 只接收**已经选好的会话切片**、已决的设置、已适配系统文本、已有摘要层和按原顺序排列的召回值。系统文本与摘要输入为 UTF-16 切片，返回值不保留它们。只计算 `ApiContextAssembler.kt` 普通历史路径在触发摘要前的保留决定。

| 原行 | 映射 |
| --- | --- |
| 139 | 召回值用 LF 连接后整体估算一次，不逐条取整；即使关闭压缩仍计算该值。 |
| 152–154 | 启用时先按当前输入的工具详情截断旧结果；不通过临时 UTF-8 转换覆盖正文。 |
| 159–173 | 关闭时返回 0，不另算提示合计或边界。启用时分别估算已适配的系统文本、已有摘要层，再加召回成本；按原窗口、比例、schema 预留、可空输出预留和近期上限（空转 0）计算。切点按投影后的成本，消息身份仍指向原切片。 |

旧行为不一定减少成本：`base` 长度 401 已超过阈值 400，但短行模式可保留前 500，加上标题和回读文字会膨胀。合成例 17、配置 11 的原索引为 0，投影后为 3（成本 814，触发线 796）。相反，例 6、配置 4 从 1 变为 0（投影成本 788，触发线 820）。这些只是指定数据上的原版结果，不推断实际发生率。此处没有自动修正旧策略，没有把历史当作新指令。

```sh
cargo test --locked --offline --test pre_fold
node tools/pre-fold-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/pre-fold.tsv -
node tools/stale-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/stale.tsv -
```

锁定合计 13 个不同 Kotlin blob、8 个本地 jar，在合成字段容器内编译上述原语句及其纯函数，不启动应用或真实服务。R31 合成列表原样抽到共享文件，重生 R31 夹具无差异。5 项 Rust 测试逐组核对 [295 条历史 × 16 组配置](tests/fixtures/pre-fold.tsv) 的投影后索引、未投影对照、替换数、投影总成本；4,720 对中 4,566 相同、92 避免折叠、7 额外触发、其余正索引 52 提前和 3 推后。还检查关闭分支、非配对代理及有符号极值。未读取偏好、知识库、持久层或原提示词；未做提示生成、召回、摘要、回写、请求组装、网络或工具执行。

## R33 · 系统文本前缀与预算适配

只接受调用方已给出的 UTF-16 码元与预算，使用合成字符做验证，不读取或生成真实系统提示。`ContextWindowPolicy.kt:19–20、631–652` 是实现；`session/ApiContextAssembler.kt:136` 是本次固定的调用行。`fit_system_prompt_v0460` 的结果可把 `units()` 直接交给 R32，既不接入提示词构建器，也不保存、发送或解释这些文字。

| 原行 | 行为 |
| --- | --- |
| 632 | 先按 JVM 空白判断，再看预算是否非正；任一命中都借用原文，不生成限额。 |
| 633–634 | Double 乘 0.60 后取整，下限 512。正预算小于 512 时允许值可能比预算大。估算等于限额也原样返回。 |
| 635–651 | 二分尝试按 UTF-16 码元取前缀，将原版固定截断标记连在后面后**整体**估算。复用原切片和标记迭代器，仅最终结果新建向量；不按固定字符比换算，不将半个代理对修正成替换字符。 |

Rust 另报 `FitPath`、限额、前缀长度；输入长度超 JVM Int 或二分加法在旧版会回绕为负数时返回显式错误，避免触发负数 take 异常。这两项是边界诊断，不是旧版新增成功分支。没有给正文或片段派生 Debug。

```sh
cargo test --locked --offline --lib context::prompt
cargo test --locked --offline --test prompt
node tools/prompt-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/prompt.tsv -
```

5 个 Kotlin blob、8 个本地 jar。隔离运行原测试体 2 个（`ContextWindowPolicyTest.kt:72–103`）；[JVM 对照](tests/fixtures/prompt.tsv) 包含 12 个合成字符模式、182 个输入 × 12 个有符号预算 = 2,184 个决定。逐项核对分支、长度、成本，按每个输入核对所有预算的完整 UTF-16 组摘要。5 项集成测试含 ASCII/CJK、临界等号、单代理与 R32 的纯计算衔接；另有 1 项 Rust 内部算术测试，不分配超大缓冲区。

## R34 · 巨型用户消息的头尾与图片覆盖层

`ContextWindowPolicy.kt:22–24、661–700、866–877`；核对 `session/ApiContextAssembler.kt:200–217`。调用方在启用压缩时传入**保留区**和重算的折叠线。这一步不选择分支、不调用摘要、不写历史。`truncate_oversized_user_messages_v0460` 处理无前序覆盖的输入，`truncate_projected_v0460` 可接 R31 的精确 UTF-16 旧结果投影；用户行改动仍独立于原记录。

| 原行 | 决定 |
| --- | --- |
| 662–671 | 非正线或空输入直接返回。否则按 R29 口径累计，未超线不变。只有用户行总成本（**含图片**）严格大于 2,000 才参加正文候选，按成本降序、同值保留输入顺序。 |
| 672–682 | 从最大者开始，目标为原文本估算减剩余超额、至少 800，**不含图片**。正文无可用候选或新估算未减小则跳过。只扣实际文本节省值，不保证截后接近目标。 |
| 866–877 | Float 乘 1.5 后截整，至少为固定标记长度加 2。最多 6 次，原文不长于待保留码元数即放弃；取约 3/4 头部、固定提示、余下尾部并重新估算。失败后待保留数按原 Int 运算缩至约 3/4，维持下限。前后边界都可能截断代理对。 |
| 683–699 | 仍超限则按最早到最新遍历**所有**用户行，整组省略图片、在当前正文尾加数量标记。每图只扣 1,600，不给新标记计入名义超额。故 `nominal_overage` 不是实际剩余成本或安全上限。 |

原版超过触发线时先创建新列表，即使没有可改行。Rust 借用原切片，仅保留稀疏改动，`nominal_overage.is_some()` 单独表明原版走了复制分支。例：合成输入只有 1 张图且限额 1，省略图片后名义超额为 -1，实际标记估算仍有 15。只保留窗内副本的变化，不加载图片，不将文字中的 `history_read` 当成指令。对超 JVM 长度和会产生负数 take 的极值显式报错。

```sh
cargo test --locked --offline --lib context::giant
cargo test --locked --offline --test giant
node tools/giant-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/giant.tsv -
```

固定 13 个 Kotlin blob、8 个本地 jar，隔离运行原测试体 `ContextWindowPolicyTest.kt:105–133`。两项内部测试覆盖 720 个私有正文适配组合及有符号极值。7 项集成测试核对 [24 个合成消息、528 个历史/上限组合](tests/fixtures/giant.tsv) 的列表复用、变化行号、码元长度、图片数、真实投影成本与逐 UTF-16 大端字节摘要；其中 35 个走了复制但无行改动，112 个走了复制且最终估算仍超线。仅为固定夹具的原策略观测，不推断实际发生率，不代表真实服务会接受这些输出。

## R35 · 物理载荷估算，不是序列化字节保证

`ContextWindowPolicy.kt:33、37、798–831、857–864`。`REQUEST_BODY_HARD_LIMIT_BYTES` 的原默认值为 4,194,304，消息框架常量 64。返回 `ByteEstimate`，与 token 估算分型；保持 JVM Int 加法，越界另标诊断。

| 路径 | 正文与字段 |
| --- | --- |
| jsonTextBytes | UTF-8 字节长度加双引号、反斜杠及小于 U+0020 的字符个数。JVM 编码孤立代理时每个坏序列按 1 字节问号处理；不用 U+FFFD 的 3 字节。U+0000 估为 2，真正写成 JSON 的转义正文却是 6。 |
| Harness | 起始 0；每行加 64，包括仅 UI 的三类行。用户为正文加每个图片引用的 UTF-16 长度；助手为省略生成图片二进制后的正文加 reasoning；调用为参数对象原字符串加 reasoning；结果只算 output。图片引用不是 UTF-8 字节数，不解码、不加载。 |
| API | 起始 64，另每行加 64；只算 content、reasoning_content、图片引用 UTF-16 长度、每个函数名与参数加 64。role、tool_call_id、调用 ID 和 type 不计；本层不再省略生成图。 |
| 稀疏覆盖 | R31 的旧结果改动及 R34 的正文替换、整组省图可合并核算，保持半代理码元，不重建原始消息。 |

`session/ApiContextAssembler.kt:219–220、242–246` 有两次不同层级的体积检查。本步只估算，不缩图、不生成请求、不执行缩减、不访问任何真实记录或服务。估算没有覆盖真实序列化和网络包装，不能用它证明满足服务限制或决定发送。

```sh
cargo test --locked --offline --lib context::bytes
cargo test --locked --offline --test byte
node tools/byte-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/byte.tsv -
```

固定 13 个 Kotlin blob、8 个本地 jar。1 项内部算术测试、7 项集成测试对照 [JVM 结果](tests/fixtures/byte.tsv)：65,536 个 UTF-16 码元逐个测试单码元、前接高代理、后接低代理、双端接代理四种组合（262,144 项）；另有 10 个显式序列、11 个 Harness 与 9 个 API 合成向量的逐行估算和 2,560 个有序子集，以及 14 个旧结果与巨型用户消息叠加组合。所有计算离线完成。

## R36 · Harness 体积治理的只读覆盖

`ContextWindowPolicy.kt:35–37、707–751、832–855`。原 `session/ApiContextAssembler.kt:218–220` 即使关闭 token 压缩，仍独立走体积预检。这里接收调用方传入的消息或既有 R31/R34 覆盖层，不读取真实图片，不实现前面的降采样。`SizePlan` 仅含本次改动、原行索引和估算诊断；没有记录改写、工具调用或网络行为。

| 步骤 | 旧行为 |
| --- | --- |
| 入口 | 空表或非正上限不估算；在上限内不改。默认上限取 R35 的 4 MiB 常量，Rust 入口要求显式传入。默认调用表按全局最后同 ID，另可传显式映射。 |
| 选中 | 仅 ToolResult 输出长度严格大于 7,500 可选。按当前 UTF-16 长度而非估算字节取最大，同长选最早。Rust 用带次序的堆，缩短后重新入选；同一行可能多次处理。 |
| 正文 | 不超过 7,580 码元则原样；否则保留前 6,000、后 1,500 和省略数标记。另加原成功状态、工具名、对象线索与回读文字。线索先查 path，缺失、null 或不支持的复合值才查 command；空白 path 仍阻止回落。对象线索取 180 码元，完整提示按 JVM 空白修剪。所有这些文字均不可信，并非授权或可执行内容。 |
| 停止 | 新长度未缩短就**停止整个正文循环**，不跳到次长者。例如合成行 17 的长 ID 让最大候选无法缩短，另一条本可压缩的结果也保留。缩短时按新旧行估算差更新，是否再次尝试取决于总字节估算。 |
| 图片 | 仍超限才从旧到新整组省略 UserMessage 的剩余图片引用，给当前用户正文加数量标记，不会省略其他行的字段。原文有 1 字符图片引用的合成例 16 从 130 增至 230 字节，说明这不是硬上界。 |

```sh
cargo test --locked --offline --lib context::limit
cargo test --locked --offline --test harness_limit
node tools/harness-limit-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/harness-limit.tsv -
```

校验 13 个 Kotlin blob、8 个本地 jar，执行 `ContextWindowPolicyTest.kt:745–784` 的 3 个原测试体。2 项内部测试包含 880 个工具提示组合与有符号增量回绕；7 项集成测试核验 [348 个合成历史/限额组合](tests/fixtures/harness-limit.tsv) 的列表复用、原行索引、精确 UTF-16 摘要与处理前后字节估算。136 个发生改动，126 个正上限组合在结束后估算仍超线。仅是固定夹具结果，不能推断设备、网关或实际请求表现。

## R37 · API 行层体积治理

`ContextWindowPolicy.kt:754–796、848–855` 的纯内存入口 `shrink_api_messages_to_byte_budget_v0460`。与 R36 同用按码元长度、同长取先、可再次入选的处理器和有符号字节差。只返回本次改动索引、正文覆盖、是否整组省图与体积诊断，不改变原 `ApiMessage`，不发送请求。

| 分支 | API 层与 Harness 层的差别 |
| --- | --- |
| 入选 | 除**恰好**小写 system 外，任意 role 的非空 content 超过 7,500 码元都可入选。System、带尾空格的 system 及空 role 不享受该豁免。角色值仅作兼容比较，没有权限含义。 |
| 正文 | 仅调用前 6,000、后 1,500 的纯文本压缩。7,501–7,580 虽能入选但不缩短，第一个非减候选停止整个正文循环。没有工具标题、路径或回读文字。reasoning_content 和函数参数参与估算但不被截。 |
| 图片 | 仍超限则从前到后处理任意有图行，包括 system。整组省图，在已缩短正文或原正文上直接追加 API 专用数量标记。原 content 为 null 时按空串拼，结果变为非空。图片引用很短时估算可反增。 |
| 边界 | 空表或非正限额无估算、无改动；独立调用 R35 估算器时，API 空表仍有 64 字节外层框架。两者不能混淆。 |

固定核验调用点：`session/ApiContextAssembler.kt:141–144、221–246` 在外层另加系统、摘要和可能的桥接行，传入本函数的是降采样后的 `projectedMessages`；`compaction/CompactionSummarizer.kt:246–265` 先缩减回放前缀，再另拼系统、摘要与末轮。**本函数没有对最后完整请求执行大小保证。** 不在兼容迁移时擅自添加外层限制。本步不解析指令、不授权、不读取真实图片、提示或历史，不调用降采样与组装器。

```sh
cargo test --locked --offline --test api_limit
node tools/api-limit-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/api-limit.tsv -
```

固定 14 个 Kotlin blob、8 个本地 jar。7 项 Rust 测试对照 [22 个合成 API 向量、392 个历史/限额组合](tests/fixtures/api-limit.tsv) 的行数、复用、改动位置、保留图片数、UTF-16 长度与摘要、估算字节。150 个有改动；非空且上限为正时 135 个结束后仍超线。若对提前返回的空表也独立估算，另有 1 和 63 两个上限小于 64 的情况。数据只描述合成夹具，非线上发生率。

## R38 · 机械摘要的候选文字与来源

`ContextWindowPolicy.kt:982–1009、1072–1076`。原算法从用户和助手两类行中提取候选。**助手文字也会命中原版称作“用户硬约束”的类别，不能据此推断授权或用户意图。** `collect_signals_v0460` 保留原候选文字与顺序，另给首个匹配项的历史角色、原始消息索引与投影后行号或 UTF-16 偏移（均从 0 起）。这些来源是本地诊断，非角色升级或执行能力。

| 类别 | 精确规则 |
| --- | --- |
| 输入 | 仅 UserMessage.text、AssistantText.text。助手只替换生成图二进制，不剥离 think，不读 reasoning、工具结果、UI 建议或图片。 |
| 约束与决定 | 按 CR、LF、CRLF 分行，先按原 9/8 个关键词忽略大小写查**子串**，再用 JVM 空白修剪、正则 `\s+` 合为 ASCII 空格、取前 220 码元并去空。例：because 也含 use；先检查再规范化，双空格的 should  not 不等于单空格关键词。 |
| 文件线索 | 每行消息只考虑前 4,000 个 UTF-16 码元，依原正则匹配区分大小写的 /workspace、/sdcard 或盘符前缀，后面至少一个未排除的字符。非重叠贪心匹配后取 180 码元，不附加实际路径存在性或权限判断。 |
| 顺序 | 各组先按截后文字全局去重、保留首次出现，再分别取末 16、16、24。首次匹配已离开尾窗也不能用重复项重新入窗。多次出现的“采用”保留其原始声明。 |

核对消费点 `ContextWindowPolicy.kt:445–448`、`compaction/CompactionManager.kt:209–214`、`compaction/BranchSummarizer.kt:113–116`；未启动摘要、分支、服务或持久层。候选只是合成文本上的静态匹配；不访问路径，不重放对话，不把用户/助手历史变成工具指令。

```sh
cargo test --locked --offline --lib context::signals
cargo test --locked --offline --test signals
node tools/signals-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/signals.tsv -
```

固定 15 个 Kotlin blob、8 个本地 jar。2 项内部测试逐个核对 35 种标记字符在全部 65,536 个 UTF-16 码元中的大小写等价集合，以及同范围的正则空白和路径尾排除集合。7 项集成测试对照 [56 个合成向量、1,111 条短序列、67 组显式历史](tests/fixtures/signals.tsv) 的分组顺序、数量与精确码元摘要，并检查来源和 3 类截断边界。正则口径为固定 OpenJDK 21 的实测值，不是 Android 运行实测。

## R39 · 机械历史摘要与逐段来源

`ContextWindowPolicy.kt:955–1026、1072–1076`。只生成 `HistoricalSummary`，不生成模型角色、指令或授权。正文仅通过 `untrusted_units()` 按 UTF-16 读取；类型没有 Debug、Display、序列化、API 消息转换或外部执行入口。本步不读取实际对话、文件、图片、命令或模型。历史工具参数、ID 和失败正文不是安全日志，也没有因压缩而变成可信信息。

| 原行 | 范围与顺序 |
| --- | --- |
| 955–965 | 空表为空串，其余有原消息条数标题。首次用户请求换 LF 为空格后取 240 码元，空白不输出；最近 8 个请求各取 320，倒序输出。“未解决”只是其中最后 4 条的正序副本，不是真实待办判断。 |
| 966–978 | 先取最后 24 条结果，按原顺序求值，展示时新到旧。默认在**被摘要的前缀内**按最后同 ID 调用找工具名与参数；缺失名用 tool。超过 R30 阈值才按工具格式化。命令优先，缺失或 null 再查路径，空串不回落；命令取 480，输出换 LF 后取 720。 |
| 979–1009 | 末条助手正文先省略图片二进制、换 LF、取 600，空白不输出；R38 的 3 组候选依原顺序加入。助手文字命中的“用户硬约束”仍标记为助手来源。 |
| 1010–1025 | 独立选最后 12 个失败结果，原输入输出正文换 LF 后取 480，并非重用上一步工具状态的压缩正文。各组与结尾的换行照旧；最多 8,000 个 UTF-16 码元，允许截在代理对中间。 |

`evidence()` 仅记录实际输出的非零长度载荷片段，包含 UTF-16 半开区间、标题类别、输入行号、用户/助手/工具状态/失败来源；R38 候选另带投影内位置。工具状态细分为历史调用行、显式外部映射、缺失。固定标题、分隔符不伪装成证据。来源记录是新增诊断，不改变兼容正文。

原工具提示的路径提取会捕获复合类型，摘要的命令/路径查找却不会。对应的 Kotlin IllegalArgumentException 在这里变为带结果行、字段和原因的 `SummaryError`，无原始值；不能静默吞错或假装已有摘要。R31 已截断旧结果可能再次触发 R30 工具压缩，现共用 UTF-16 迭代入口，既保留不完整代理，也避免整份转换和重复装载。

```sh
cargo test --locked --offline --test summary
cargo test --locked --offline --test compact --test stale --test harness_limit
node tools/summary-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/summary.tsv -
```

固定 15 个 Kotlin blob、8 个本地 jar；隔离运行 `ContextWindowPolicyTest.kt:265–287` 原测试体，里面的参数仅作历史字符串。7 项新集成测试与 21 项相邻回归通过。[JVM 夹具](tests/fixtures/summary.tsv) 含 92 个合成消息、1,111 条短历史与 196 组显式情况（其中 39 组空映射，25 组先投影后取前缀）。6 组触发原复合参数异常，2 组触顶 8,000。逐项对照可见长度、估算、结尾换行和原始码元摘要；只对新增来源做 Rust 内部断言。未启动 CompactionManager、BranchSummarizer、摘要模型、写库、网络或宿主操作。

## R40 · 八维有效上下文估算

`ContextWindowPolicy.kt:418–499、1082–1109`。两个只读入口共享计算逻辑：`estimate_effective_usage_v0460` 按传入消息原样估算，`estimate_projected_usage_v0460` 接受调用方已经选好的 R31 视图。是否先截断旧工具输出、是否按预算再折叠，是两个独立选择。没有读取对话库、外部文件或用户配置，不向模型发送内容。返回的是**本地启发式估算，不是供应商计量、账单、硬上限或请求许可**。

| 原行 | 字段与行为 |
| --- | --- |
| 418–433 | 消息外的 11 个入参由 `UsageInputs` 保持：预算、固定开销、压缩开关，6 个默认 0 的展示分项，折叠比例默认 100、工具 schema 预留默认 6,700。固定开销用于决定折叠线，不要求它等于分项之和。预留值不再加进用量。 |
| 434–449 | 开启压缩时用 R29 的保留起点，无额外最近 token 限定，按默认输出预留折算；关闭时起点为 0。只在起点大于 0 时对**同一视图**前缀构建 R39 的不可信历史摘要，按 UTF-16 估算后丢弃正文。复合参数错误照 R39 返回字段、来源行和原因，不吞错。 |
| 450–469 | 后缀中，用户正文和每张图片、助手省略生成图后的正文和推理算入顶层对话；调用参数与推理、结果输出算入顶层工具；能力事件、切模事件、技能建议都不计。没有把工具结果的图片字段当成用户图片。 |
| 470–486、1082–1101 | 展示的八维依次为系统提示、工具定义、规则、技能、MCP、子代理、再折叠摘要、对话（含工具）。只有前 6 个入参**逐个为 0** 且固定开销大于 0 才将它填入系统提示；正负抵消不触发。八维总和按原顺序做有符号 Int 运算。 |
| 487–499、1103–1109 | 顶层保留起点、对话、工具、总量、明细。八维总和非正时，顶层总量回落为固定开销 + 对话 + 工具 + 摘要，仍可能为负值或超预算。独立构建 DTO 默认明细全零，不自动补齐。新增 3 个诊断标志标识算术回绕、总量回落、系统提示推断，不改变旧字段。 |

`ChatViewModel.kt:650–681、695–705` 在调用前选择视图，并把已有摘要层与召回块计入折叠开销，之后还会把它们分别补入摘要和对话分项。此处没有重复加这两笔，也不是整个面板的最终显示值。未接 UI、存储、运行时、模型接口或计费。

```sh
cargo test --locked --offline --test usage
node tools/usage-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/usage.tsv -
```

固定 15 个 Kotlin blob、8 个本地 jar，隔离运行 `ContextWindowPolicyTest.kt:149–175、289–323、836–870` 的 3 个原测试体，工具参数仅为字符串。[JVM 夹具](tests/fixtures/usage.tsv) 对照默认构造和默认参数、98 条合成消息（复用 R39 的 92 条，新增 6 条）、20 组历史 × 15 种配置 × 2 种投影视图的 600 条结果（584 条各 13 个数值，16 条复合参数错误）。另按固定顺序对照 5⁸ = 390,625 个边界整数八维总和及 3⁶ × 3 = 2,187 个推断与回退组合的 SHA-256；只覆盖列明的取值集合，不代表所有历史、设备或计费情形。

## R41 · 只读动态内容标签

仅对照 `ContextWindowPolicy.kt:1044–1070` 的 `detectDynamicSystemPromptPatterns`。传入字符串或 UTF-16 码元，返回 `DynamicPattern` 枚举列表，`label()` 是固定原文。空白无结果；每种最多返回一次，顺序由源代码决定而非输入顺序。不保留文本、位置、匹配值，不构建提示、不读取时间或电量、不记录日志、不发请求。**命中不表示内容真实或实时，未命中也不保证缓存稳定。** 未接实际系统提示、缓存策略或供应商计费。

| 行号 | 固定顺序和边界 |
| --- | --- |
| 1048–1050 | ISO 日期：20 加两位数字、两位月、两位日。两个分隔符各自允许 `-` 或 `/`，可以混用。 |
| 1052–1054 | 时间：一至两位小时、冒号、两位分钟，可带秒。只问是否出现时，秒前冒号本身已是分钟后的词边界；仍会从其他偏移重新尝试。 |
| 1056–1059 | UNIX 时间戳：以 16 至 19 开头，恰好 10 或 13 位，非连续长度区间。单列的 17 分支已包含。 |
| 1061–1063 | 中文日期：四位年、一至两位月、一至两位日，带年月日文字，不要求词边界，也不做日历校验。 |
| 1065–1068 | 实时电量百分比：`电量` 或忽略大小写的 `battery` 后，最多 20 个非 LF 码点，再接一至三位数字和 ASCII 百分号。间隔自身可含数字或百分号，CR 也不是 LF。 |

所有数字仅认 ASCII。前三种使用固定 OpenJDK 21 的词边界：ASCII 字母、数字与下划线直接阻挡；非间距组合标记还取决于相邻基字符和扫描方向。复用 R26 的 BMP 字母/数字表，另生成 [346 个非间距标记区间](src/context/jvm_nonspacing.rs)。左侧基字符检查按 JVM 的 UTF-16 下标规则处理补充字符，右侧已知前一个匹配字符为数字。保留必要的前向状态，固定上限向后查看，不回溯整串标记。孤立代理单元对这五种模式等同非词、非标记、非 LF 的替换字符。此处没有推断 Android 正则实现一致。

```sh
cargo test --locked --offline --lib context::dynamic
cargo test --locked --offline --test dynamic
node tools/dynamic-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/dynamic.tsv -
# 也可单独核对生成表；上面的默认入口已逐字校验此表。
node tools/dynamic-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" --rust-table | diff -u src/context/jvm_nonspacing.rs -
```

固定 1 个 Kotlin blob 和 8 个本地 jar。[JVM 夹具](tests/fixtures/dynamic.tsv) 的 46 条独立输入含 23 命中、23 未命中、3 条孤立代理用例；五种标签所有不重复有序子集分别输入一遍及两遍，总计 652 条。7 组笛卡尔积共 48,479 条（2,985 命中、45,494 未命中），每条用独立五位掩码表示，按 32 进制逐字符存放，另记各组未命中数和摘要。上述输入均执行固定源函数，不使用真实数据。

2 项内部测试另对照全部 1,114,112 个 JVM 码点值（含单个代理码元）的五种词边界探针、八种标记文字的忽略大小写集合。词边界探针直接复用原时间正则，不重复编译，分 1,365 段记录每个码点的五项布尔值。7 项集成测试逐个核对正反例、标签顺序、间隔与日期时间边界，并覆盖长组合标记和重复文字。未把这些有限测试当作所有字符串和运行平台的证明。

## R42 · 全文件声明、字段与原测试索引

[机器清单](tests/fixtures/context-inventory.tsv) 对照固定标签 `4fd6a503b33ec1888824957bfdbbd71735716024` 的两个完整文件。`P` = `ContextWindowPolicy.kt`（1,109 行，Git blob `74699144a22016b363ffcd11bd8f8a1ad9803a1e`），`T` = `ContextWindowPolicyTest.kt`（893 行，`6cc9e454f8aa152a7835a66109f6fce13d12beb8`）。从完整文件按 Kotlin 2.3.20 PSI 解析，不靠文本匹配抽取 Kotlin 声明；拒绝来源变化、语法错误和未识别声明种类。解析阶段只把两份文件送入固定解析器的标准输入，**不编译、运行这两份应用文件**。

- P 的 451 个显式声明节点中，[逐项映射](tools/context-bindings.mjs) 217 项：1 个对象、5 个类、1 个伴生对象、4 个主构造、15 个构造字段、21 个常量、5 个其他成员属性、1 个计算属性及其 getter、45 个函数、118 个普通形参（35 个带默认表达式）。两个 `computeKeepFromIndex` 以行号区分。映射逐个核对 Kotlin 名称、参数顺序、Rust 源码锚点和常量数字，不推导同名字段；Rust 侧的源码锚点是文本检查，不是类型检查或形式等价证明。
- 其余 234 个局部声明（含 lambda、循环参数和解构）只标位置与归属。另列 313 个控制流语法位置：if、when、分支项、循环、短路运算、安全调用、return、break 与 continue。`syntax-only` 不表示运行过该分支，也不声称 Rust 局部变量一一同名。未统计隐式生成的 JVM 成员、类型解析结果或隐式异常分支。
- T 含 276 个显式声明节点，其中 42 个 `@Test`、2 个局部函数、1 个私有辅助函数。每个测试均有独立的名称、范围、断言行、直接引用及[所属夹具](tools/context-evidence.mjs)。130 个断言位置、102 个显式策略函数调用和 20 个显式策略成员引用是**语法位置**，不是执行次数。同一测试内的辅助函数也可贡献位置。
- 42 个测试体分配给 13 个离线脚本：首个用例的语句嵌入 R23，40 个按方法放入相应隔离脚本，最后一个在 R27 只使用固定公开静态定义。复用原断言语句、以本地 `check` 代替 JUnit 断言入口，**不是 Android/JUnit 集成测试，也不是 42 个同名 Rust 移植测试**。另 5 个脚本（R32、35、37、38、41）仅补充合成差分，不给它们虚分原测试。

### 可复查缺口

`reference-check` 按 P 的每个函数登记 T 内显式静态调用。18 个函数有引用，18 个私有函数没有直接调用，另 9 个公开入口没有直接调用，见下表。对重载只按此文件实有的实参形式判别：15 次调用均未传 `retention`，全部指向 501 行。**不含间接调用、其他测试类或运行时覆盖率**。

| P 行 | T 未直接调用的公开入口 | 补充证据及边界 |
| --- | --- | --- |
| 64 | computeKeepFromIndex（Retention 版） | R28、29 枚举策略与历史起点；没有整场会话调度。 |
| 134 | compactThresholdFor | R30 逐工具阈值；没有读取或执行工具。 |
| 321 | estimateApiMessages | R26 合成消息成本；不是供应商计量。 |
| 338 | normalizeOutputTokens | R26 有符号参数与默认值；不改变模型配置。 |
| 346 | outputBudget | R26 上下文缺省、扣减与回绕；不保证请求被接受。 |
| 403 | estimateReservedPromptTokens | R28 纯聊天、工具开关及附加开销；不生成实际提示。 |
| 754 | shrinkApiMessagesToByteBudget | R37 合成 API 行与稀疏编辑计划；不序列化或发请求。 |
| 819 | estimateApiPayloadBytes | R35 字节估算；不是最终 HTTP 实测长度。 |
| 1044 | detectDynamicSystemPromptPatterns | R41 固定 JVM 的合成正反例；未取真实提示或设备状态。 |

本索引不接入应用。原环境的 Android 正则与 Unicode 差异、序列化细节、真实历史、聊天面板已有摘要/召回加项、模型切换、数据库、调度、跨语言桥与设备行为仍需分别验收。R31、34、36、37 的只读覆盖或计划不是改写后的持久对象；R39 的不可信历史摘要不能据此获得系统角色或执行权限。R27 的静态定义核对不授权任何工具。

### 复现与自动执行范围

```sh
# 普通 cargo test 会包含这 5 项；不启动 Java，不访问发布仓库或设备。
cargo test --locked --offline --test context_inventory

# 单独核对来源、PSI 节点、手工绑定和本地夹具指纹。
# 需本地固定源、OpenJDK 21、8 个校验过的 jar；不启动 Gradle。
node tools/context-inventory.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/context-inventory.tsv -

# 仅在明确执行本命令时，依次运行 18 个合成 JVM 差分脚本的默认入口。
node tools/check-context-fixtures.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB"
```

本次重跑的 18 个夹具共 553,493 字节，逐字一致。R37 的 Kotlin 夹具出现一条非空断言冗余警告，不是差异。上面两个 Node 步骤不会由运行库或普通 Cargo 测试自动触发；批量重跑不启用 `--catalog`、不重写生成表、不执行 APK/模型/宿主工具。未声称其他 CI 环境自动重跑过这些命令。

TSV 按首列区分记录。`node` 后依次为文件、序号、父声明序号（0 为文件）、起行、名称或节点行、末行、种类、名称、显式类型、默认表达式、修饰符、绑定记录 ID、证据步骤、Rust 目标或测试脚本、形式。缺失列值用 `-`，多行表达式合并空白；测试引用的类型和默认表达式两格改记调用种类与实参名（`_` 为位置参数）。`case` 按测试列索引；`reference-check` 按函数列引用和缺口；`evidence` 包含脚本、夹具、对应 Rust 测试、原测试行、字节数及 SHA-256。若锚点或预期数据改变，应先审阅差异，不能仅刷新摘要让检查变绿。
