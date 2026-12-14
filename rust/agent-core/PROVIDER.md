# 模型请求行为核对

基线与主 README 相同。以下是纯逻辑，未接入 Android、Flutter、网络或真实模型。模型输出、错误文本和历史消息均不能提供宿主权限；重试网络请求与重复执行工具是两件事。

## R10 · 单轮重试

对应 `effects/RetryPolicy.kt:3–26`、`HarnessLoop.kt:1226`、`HarnessProviderRunner.kt:26–42,67–434,525–636` 和 `ContextWindowPolicy.kt:337–339`。事件写入、锁、时间流逝、HTTP 响应和数据库由宿主负责。

| 输入 / 状态 | 读写规则 |
| --- | --- |
| enabled、maxRetries、baseDelayMs | 负次数和负延时拒收。默认开启，5 次，1,500 ms。第 n 次乘 2 的 n−1 次方，指数不超过 62，乘积饱和到 Long.MAX_VALUE。n 必须从 1 开始。 |
| estimatedInput、networkLimit、netRetry | 初始估算达到 64,000 时网络预算降至不超过 1；否则取原设置。开始请求时展示次数为 netRetry+1，分母固定为 networkLimit+1。仅成功时返回原始估算给指标。 |
| maxTokens、outputReduced | 仅输出参数错误会改预算。空或非正数按 8,192 处理，减半取整，最小 1，只改一次。 |
| foldAttempted、imagesStripped | 独立的一次机械折叠机会、一次去图机会。两种去图分支共享后者，不能因换异常类型再降级。 |
| active、hasBody、hasKnowledgeSources、imageCount | 每次从真实会话重读。正文长度大于 0 就有正文；仅有推理不算。知识库引用和图片数量必须来自实际请求。 |
| Requesting / Folding / Done | 折叠进行中不得发起新请求。成功和终止均关闭本轮，拒绝过期回调。 |

### 异常分派顺序

| 源位置（HarnessProviderRunner.kt） | 下一步 | 流式缓冲区 / 持久化 |
| --- | --- | --- |
| 204–209 取消 | 传播取消 | 非取消区保存正文；写入失败或正文为空则移除气泡。 |
| 210–222 本地处理 | 失败，绝不重发 | 保留已有正文，否则移除。回调内即使 IO 失败也必须分类为本地异常；取消例外。 |
| 223–248 限流 | 额度耗尽直接失败。其他情况共用计数；超过普通预算则向上抛出，否则采用结构化 Retry-After 秒数或 min(次数×2,60)。 | 耗尽移除气泡；超预算保留已有正文；等待逐秒响应取消。 |
| 249–262 输出参数 | 首次降低输出预算，第二次向上抛出 | 第二次不在此分支结算。 |
| 263–321 输入超长 | 知识库问题不压缩历史。否则先请求一次机械折叠，成功才重组；失败或再次超限时可在内存去图一次。 | 不能恢复时保留已有正文。去图后不能重新从存储组装含原图的消息。 |
| 322–342 空响应 | 共用计数，超过 2 次明确失败，不当作正常完成 | 失败时移除气泡。 |
| 343–375 IO | 已停的连接关闭按取消处理。其他情况共用计数；瞬态故障预算至少 3，超出向上抛出。 | 超预算保留已有正文。检查从自身开始的前 10 层原因：Socket、InterruptedIO（含超时）、SSL、EOF、TransientHTTP。 |
| 376–400 其他异常 | 对 9 种不支持图片的文案，有图且未去图才降级。否则失败。 | 失败时保留已有正文。 |

每一项 `ResetAndRetry` 都要求清空正文、推理和界面气泡后再发起请求。只有 IO、限流、空响应三种重试计入 streamRetry 和共用网络计数。宿主必须在请求、等待、折叠、重组、投影和写入各阶段检查取消，且不能把本地处理错误交给 IO 重试。专用异常分支的 ensureActive 与普通 IO 的部分正文保留路径并不相同。

原版边界：

1. `RetryPolicy.enabled=false` 会使属性 maxAttempts 为 1、延时为 0，但请求循环读取的是 maxRetries，瞬态与空响应也另有预算。这不是全局停发开关。业务入口固定使用 NETWORK_DEFAULT。
2. 大上下文瞬态故障的实际尝试次数可能超过界面分母；此处按原版保留，不能把分母当作全局预算。
3. Int 型 maxAttempts 加法按 JVM 回绕；Rust 对真实失败计数溢出额外选择关闭本轮，不继续发送。
4. 紧急折叠的窗口计算、上下文组装、HTTP 分类、增量缓冲、UI 文案、计费、真实网络与落库并非本步实现。输出错误和请求超长不能统一归入普通 IO。

### 复验

```sh
cargo test --locked --offline --test provider_retry
node tools/retry-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/retry.tsv -
```

固定 8 个 Kotlin 源码及测试 blob；核对 8 个 catch 顺序、7 处基线重置、3 处计数递增和指标、9 条去图匹配文案。[36 组预算和 80 组延时](tests/fixtures/retry.tsv)由 Node 整数算法独立生成。15 个 Rust 测试还覆盖环形异常链、错误混合顺序、折叠等待、取消、终止及晚到回调。未执行 JVM 集成测试。

## R11 · HTTP 错误兼容路径（不是成功响应解析器）

Rust、Cargo、rustfmt、Clippy 使用 1.85.1 工具链。固定 serde_json 1.0.145，启用对象插入顺序和原始值支持，传递依赖锁在 Cargo.lock。首次在干净环境使用 `cargo fetch --locked`，后续完全离线测试。没有真实凭证、HTTP 请求、模型调用或设备操作。

| 入口 | 非流式 | 流式 | 其他异常的文案入口 |
| --- | --- | --- | --- |
| Chat | `ProviderClient.kt:73–102` 完整错误体 | `114–167` 前 512 个 UTF-16 单元 | 公共模板。含 stream_options 的普通拒绝允许在首次带 usage 的流请求中去掉该选项再试一次，已取消不可再试。 |
| Responses | `ResponsesApi.kt:51–73` 完整错误体 | `76–107` 前 512 个 UTF-16 单元 | `472–490` 先取 error 对象，再找 response.error；没有可用 message 时取正文前 512 个单元。 |
| Anthropic | `AnthropicApi.kt:48–70` 完整错误体 | `143–174` 完整错误体 | `618–634` 只读 error.message，缺失时取正文前 512 个单元。 |

1. `ErrorResponse::classify_v0460` 对 2xx 不返回错误；其余先处理 429、500–599，再按 413、输入超限、输出参数错误、普通拒绝判定。6 条传输路径都在上游注册了取消时关闭 socket 的钩子；本步**没有**实现网络或替代关闭钩子。消费分类前仍须检查取消。
2. `ProviderClient.kt:1251–1382`：首部只检查可选 BOM、前导空白和对象/数组首字符，不保证 JSON 可解析。公共模板区分 HTML、非 JSON、413、403 免费额度、鉴权、余额、限流、404、其他有/无细节。429 和 5xx 使用公共模板。先检测完整上下文溢出词组，再查输出字段和错误措辞的组合。
3. Retry-After 数字按 1–300 秒钳制；仅 429 还允许未来的日期，RFC 1123 解码由受信宿主回调提供，向 Rust 返回 epoch 秒。5xx 保留数值，但 R10 的普通网络退避不使用该值。这里仅识别 ASCII 十进制；测试不替代平台日期解析。
4. 与上游不同的边界：从 UTF-16 截断到半个代理对时用替换字符；serde_json 严格解析不承诺等价于所有 Kotlin 宽松解析行为。对外只返回类别、状态码、延时和匹配标记，不透传供应商错误正文、头或 URL 给日志和 UI。此处不代替其他出站 / 观测数据的脱敏。
5. 特意保留的上游误判：普通 JSON 429 先拼接「API 额度已用尽或请求频率超限」，之后的耗尽判断又查找「额度已用尽」。因此一般临时限流也可能得到 quota_exhausted=true。兼容入口只用于固定原版行为，不代表此误判应成为新策略。密钥轮换、普通限流纠正以及成功响应解码均不属于此步。

```sh
cargo test --locked --offline --test provider_http
node tools/provider-http-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/provider-http.tsv -
node tools/retry-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/retry.tsv -
```

固定 7 个 Kotlin 文件，复核 3 个协议的 6 条传输入口及取消注册。[源表](tests/fixtures/provider-http.tsv)提取 18 条上下文标记、7 条耗尽标记、4 个字段和 8 种措辞、11 个原版正反例及 429 的模板前缀。11 个 Rust 测试另含全部 100 种 5xx 状态 × 6 条入口、传输体截断、内外重试顺序、取消和诊断不返显样本文本。没有运行 JVM 或真实网络。

## R12 · 可选增强：把服务端 429 证据与本地模板分开

**这不是 v0.46.0 的等价行为，也没有自动启用。** R11 的兼容函数和原测试不变。`review_rate_limit` 仅在 HTTP 429 时附加一份对照，原版分类保留在 `legacy`。调用方可显式取 `candidate()`，但它不创建请求，也不覆盖取消、预算和密钥轮换。

- 只看供应商 JSON 的 error.code、error.type、error.message；Responses 缺少顶层 error 对象时才看 response.error。客户端拼出的中文前缀、无关字段、HTML、Retry-After 头都不能单独证明可重试。
- 保留 7 条原始耗尽标记，另外识别余额不足和常见下划线错误码。只要识别到耗尽标记，就优先于频率提示。明确的频率错误码或中英文限流措辞可以生成临时限流候选。这是保守的候选策略，不保证覆盖所有供应商的语义；resource_exhausted 仍按原版作为耗尽信号。
- 对解析失败、已截断、未知或证据不足的错误，标记 Unknown 且不生成候选。若取到临时限流候选，仍须经过 R10 的共用次数和活动状态检查；停止后不可重发。

Rust 1.85.1：`cargo test --locked --offline --test quota_review`。5 个测试覆盖 6 条入口、精确错误码、混合信号、截断、未知、嵌套响应、取消及大上下文重试上限。只使用合成文本，不做网络或真实账户实验。

## R13 · 仅内存的候选槽位与请求限速

基线 `ApiKeyScheduler.kt:14–121`、`ApiKeySchedulerTest.kt`、`ProviderClient.kt:578–587,883,1020–1083,1162–1178`。此处不读取、保存或打印用户凭证。测试仅传入合成标识，未执行任何 HTTP 请求。

| 原版字段或分支 | Rust 对应 |
| --- | --- |
| apiKeys、apiKey、requestsPerMinutePerKey | 优先非空列表，列表原本为空才读单项；之后才 trim、过滤空值、按首次出现去重。非空但全是空白的列表不会回退到单项。 |
| Selection.key、waitMillis | 返回原列表下标、旧版单项、匿名、等待毫秒或终止原因；不返回密钥。宿主须使用**相同且不变**的已授权配置快照，再按选中槽位取值并 trim。 |
| states、KeyState.requestTimes、cooldownUntil | 全池共享每个 SHA-256 指纹的时间戳队列和冷却截止时间。先查冷却，再移除时间戳 ≤ 当前时间−60 秒的请求；不限速也记入窗口。达到每分钟上限时取最短正等待值。 |
| cursors、poolId | 按有序、固定宽度的二进制摘要元组保存轮询位置，与原版按分隔符拼接 64 位十六进制摘要的分组一致。只在选中时前进。 |
| excluded、lastRateLimit | 每个逻辑请求独立排除已返回 429 的槽位。冷却默认 60 秒，范围 1–300 秒，晚到回执不能缩短。全部排除后返回最后一次结构化错误。其他异常不能切换槽位。 |
| ensureActive、delay、request | 再次选择前必须确认仍在执行；等待由宿主可取消计时器实现。真实连接终止、回调和模型配置读取均未接入。本步额外在匿名路径也检查取消，并拒绝重复选取和关闭后的回调。 |

注意：原版按结构化 429 都轮转，包含额度耗尽；R12 的对照策略没有改变该行为。此处只给出原版策略的计算结果，不自动使用账户、切换授权范围或发请求。相同 ProviderClient 需共享 Scheduler，跨线程调用用互斥锁保护，不能在网络或等待期间持锁。对外不提供原值或摘要的调试、检索及持久化接口。

```sh
cargo test --locked --offline --test provider_pool
node tools/pool-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/pool.tsv -
```

Rust 1.85.1。3 个固定 blob，5 个上游测试场景，[135 步独立符号时序表](tests/fixtures/pool.tsv)。10 个 Rust 测试还覆盖 16 线程同步首次访问、重复 / 空白、同一标识跨池、等待边界、限流后取消、工作中或终止后的重复回调。测试不代表宿主已接入互斥、密钥库或网络。

## R14 · 三协议 2xx 非流式响应

`provider_response::decode_nonstream` 只接受宿主交付的 2xx 正文。仅把内容和调用声明变为数据，不执行模型返回的工具，不接受其提供的知识库引文或计时信息。外部错误只包含类型，不附正文片段。

| 来源 | 核对过的分支 |
| --- | --- |
| `ProviderClient.kt:73–102,313–331,668–744,808–867,1020–1031` | Chat 校验所有有类型的 choice，但只投影首项。空函数名丢弃；空白参数为 {}，其余参数字符串原样保存。缓存命中字段优先级为 prompt_tokens_details.cached_tokens（含显式 0）、prompt_cache_hit_tokens、0。 |
| `ProviderClient.kt:1634–1666` | 仅非流式 Chat 提取 think 标签。多个完整块只取第一个的内容，删除全部完整块；无闭合块时才把未闭合的尾部视为推理。已有非空显式字段优先。单独剥离接口还会删除尾部未闭合块。 |
| `ResponsesApi.kt:417–469` | 按顺序拼接 message.output_text 和 reasoning.summary_text。函数 ID 依次使用 call_id、id、宿主新 ID。用量读取 input/output、缓存读取、推理。 |
| `AnthropicApi.kt:579–615` | 按内容块拼接 text、thinking 和 tool_use。input 缺失时为 {}，显式 null 为字符串 null。用原始 JSON 数字词法和对象插入顺序紧凑输出；测试含大整数、指数、-0、嵌套和转义。用量读取 input/output、缓存读取/写入。 |
| `ToolCallIdNormalizer.kt` | 仅缺失 ID 的适用位置由可信宿主提供新 UUID 的前 8 字节，生成 call_ 加 16 位小写十六进制；未提供则明确失败。非空供应商 ID 在此层不改写。持久化前的完整去重 / 清洗不属于此步。 |
| `knowledge/KnowledgeTurn.kt:11–19` | 引文的 5 个字段仅由本地投影填充。网络侧无权覆盖。 |
| `AppModule.kt:59–64`、`di/app/KoinModule.kt:112` | 忽略未知字段；不把模型输出当作配置。 |

[逐字段表](tests/fixtures/response-fields.tsv)：结果、用量、调用规格和引文共 19 个 Rust 字段；另 19 个线协议字段以只读方式校验 / 消费，不作第二份持久化模型。空正文且无调用时，去除 JVM 空白的推理若少于 16 个 UTF-16 单元则按空响应失败。计费数值本身不构成有效回复。UTF-8、严格 JSON、超出 serde_json 数值范围、重复键和特殊宽松输入不宣称与 JVM 完全同义。只有在宿主确认仍活动时才开始解码；并发取消仍须由宿主关闭连接并在落库前复核。

```sh
cargo test --locked --offline --test provider_response
node tools/response-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/response-fields.tsv -
node tools/response-fixture.mjs "$TIANXUAN_V0460" --synthetic "$TX_PAYLOADS" | diff -u tests/fixtures/response-bodies.tsv -
```

Rust 1.85.1。11 份上游 Kotlin 及测试文件按 Git blob 校验。复现最后一张表时，TX_PAYLOADS 为并行验收分支 `xuan/rewrite-parity-build` 提交 `11979bbf327124c1ebab87470e25d818ab7b87b9` 的 `tests/fixtures/openai-loopback/payloads.mjs`，先验 SHA-256。Chat 与 Responses 各两份，Anthropic 为另写的两份本地合成回复。[全部 6 份](tests/fixtures/response-bodies.tsv)已纳入独立离线测试，不需其他分支即可运行 Cargo。10 个测试未启动服务器、操作设备或调用真实模型。流式解析、文本标记工具协议、持久化和实际请求仍未接入。

## R15 · 流式缓冲、推理分流与取消

| 原版位置 | Rust 行为 |
| --- | --- |
| `StreamBuffer.kt:13–46`、`HarnessProviderRunner.kt:80–90,163–203` | 用 UTF-16 单元累计。只在有新增且距离上次发布达到 100 ms 时提供完整快照；清空时重置长度和时钟。结束时宿主仍须强制刷新。默认上限为 Int.MAX_VALUE，推理为 131,072 单元。可读原始单元；需要 UTF-8 字符串时，截断到半个代理对会用替换字符。 |
| `ReasoningTimingTracker.kt`、`ProviderClient.kt:1046–1084` | 首个推理增量开始计时，之后首个正文增量结束，或在流结束时封口；无推理则没有时长，倒走时钟下不返回负时长。 |
| `ProviderClient.kt:884–897,1100–1128,1384` | 非流式总超时与读取超时各为 300 秒；流式不设总超时。估算输入 ≤40,000 的首事件期限 90 秒，40,001–80,000 为 150 秒，再大为 240 秒。 |
| `ProviderClient.kt:139–155,198–210,299–309`、`ResponsesApi.kt:83–96,118–127,213–222`、`AnthropicApi.kt:150–163,187–196,265–275` | 每个请求单独的原子门在首个合法 SSE JSON 对象与超时之间只选一次。心跳、无效 JSON 和 DONE 不等于合法对象。加入显式 close 阻止结束后误触发。宿主仍须从连接前计时，取消定时任务并关闭实际 socket，区分超时与用户停止。 |
| `ProviderClient.kt:1675–1821` | Chat 和 Responses 使用 Demux，按原顺序切换标签和显式推理通道；跨块只保留待确认的标签前缀，末尾按当前通道刷新。Anthropic 走独立块协议。 |
| 重复保护 | 推理累计至少 200 单元后，检查末尾 12–40 单元的模式是否连续重复 4 次。原版保留最近 300 再加新块，比较只读末尾至多 160 个单元；Rust 只构造相同的 160 单元尾窗。确认重复后只通知一次，不影响正文。容量不够时通知仍发送但不追加。一般情况下回调看到完整增量，累计文本有上限。 |

回调取消或本地写入异常将阻止此实例继续发布，映射到 R10 的取消或本地错误分支，不触发 IO 重发。这里只实现逻辑与原子竞争，不代表已启动网络、计时线程、SSE 传输或 UI 更新。

```sh
cargo test --locked --offline --test provider_stream
node tools/stream-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/stream.tsv -
```

Rust 1.85.1。9 个固定 blob；[6 个上游超时向量和 198 组独立重复检测](tests/fixtures/stream.tsv)。10 个测试还覆盖并发竞争、UTF-16 截断、分时发布、混合中英文和表情文本的所有三段切分、未闭合标签、容量到顶、回调失败及取消。

## R16 · Chat SSE 字节分片与调用进度

对应 `ProviderClient.kt:113–373,481–575`、`HarnessProviderRunner.kt:163–203`。输入是宿主已经读取的响应体字节片段；没有建立连接。每次尝试须使用新实例。时钟、首事件通知、取消状态、最后一次无条件发布和存储仍由宿主提供。

| 分支 | 处理 |
| --- | --- |
| 行边界 | 任意拆分 UTF-8 字节和 CRLF；仅行首严格匹配 data:。首个 data: 之前跳过空行、event:、id:、retry: 和注释；其他正文作为完整 JSON 降级解析。之后忽略非 data: 行。 |
| 事件 | DONE 停止；坏 JSON、非对象不解除看门狗。首个对象发一次 FirstObject，不要求有 choices。只取第一个 choice 的 delta；先处理正文再处理显式推理。reasoning_content 字段存在但为 null 时不回落到 reasoning。 |
| 计量 | 更新仅发生在 prompt_tokens 可读的 usage 块；后者覆盖前者，缓存读取先看 nested cached_tokens，再找命中字段。不从模型接收本地引文。 |
| 多调用分片 | 显式 index 优先；无 index 时按 id 复用或分配未占用的合成槽；两者都没有则延续上个活动槽。按首次出现顺序输出，保留原参数片段次序。空 ID 使用宿主 UUID 前缀，空参数回落 {}。 |
| 进度 | 仅对规范化后的 write/edit 估算 content、newText 和 oldText 行数。识别原始换行与 JSON 转义，区分双反斜杠。更新间隔 200 ms，计数相同不重复发布，流结束时强制发布；不得用进度估算代替 JSON 校验或执行。 |
| 失败与取消 | 取消、超时、本地回调失败后不再推送事件。异常不回显原始响应首部。纯逻辑不能关闭 socket；待处理单行和完整降级体的大小上限须由宿主另行约束。 |

原版行为风险：非空前缀在没有 DONE 的 EOF 仍可被当作回复，顶层 error 事件也可能被跳过。此入口明确命名为 `finish_v0460`，额外返回 EndOfInput 和 reported_error 事实，不应把这类结果当作可以执行的工具请求。外层的严格拒收策略不是本步的等价行为。

```sh
cargo test --locked --offline --test provider_sse
node tools/sse-fixture.mjs "$TIANXUAN_V0460" "$TX_PAYLOADS" | diff -u tests/fixtures/chat-sse.tsv -
```

Rust 1.85.1。4 份原版 Kotlin 文件和 R14 同一份固定摘要的合成模块。[7 份合成回复](tests/fixtures/chat-sse.tsv)分别逐字节送入，并逐一验证全部 10,293 个单一字节切分位置（含首尾）。8 个测试还覆盖缺失 ID、显式与隐式槽冲突、两种进度、空流、末尾无换行、取消和回调失败。没有运行模型、工具或服务器。

## R17 · Responses SSE

对应 `ResponsesApi.kt:75–222,461–469`，复用 R15/R16 的字节缓冲、首事件原子门、回调取消和分流。新增 9 个事件标识的逐项处理：

| 事件 | 结果 |
| --- | --- |
| response.output_text.delta | 原顺序发送正文，识别跨块标签。 |
| response.reasoning_text.delta、response.reasoning_summary_text.delta | 两种显式推理都交给同一通道和计时器。 |
| response.output_item.added | 仅处理 function_call；item.id 标识槽位，最终 ID 优先取非空 call_id，否则取 item.id。 |
| response.function_call_arguments.delta | 按 item_id 拼接非空片段；可以先于 added 到达。 |
| response.output_item.done | 仅补空 ID、空函数名和未收到分片时的非空参数。独立的 arguments.done 不替代该分支。 |
| response.completed | 只读 response.usage 并停止，不从 completed.output 再拼一遍正文或工具。 |
| response.failed、error | 立刻终止，保留两种错误类别及不支持图像的匹配事实；不向上返回错误正文、code 或供应商片段。 |

与 Chat 不同，不做非 SSE JSON 降级，不为流式调用的空 ID 生成新 ID；只接收 [DONE] 也不视为协议完成。坏 JSON 和未知类型按原版跳过。未含 completed 的非空前缀仍能由原版兼容入口返回 EndOfInput，不能直接据此执行工具。新增的 StreamError 转换将实际回调取消、本地处理失败、连接超时、空回复和协议拒绝分别交给 R10，缺失受信 ID 来源按本地异常停止。宿主负责真实的 HTTP 资源上限、任务取消及 socket 关闭。

```sh
cargo test --locked --offline --test responses_sse
node tools/sse-fixture.mjs "$TIANXUAN_V0460" "$TX_PAYLOADS" responses | diff -u tests/fixtures/responses-sse.tsv -
node tools/sse-fixture.mjs "$TIANXUAN_V0460" "$TX_PAYLOADS" | diff -u tests/fixtures/chat-sse.tsv -
```

Rust 1.85.1。6 个固定 Kotlin blob；[4 份原始合成回复](tests/fixtures/responses-sse.tsv)逐字节送入，并核对全部 8,702 个单切分位置。7 个测试还覆盖顺序冲突、ID 和参数回填、失败事件、无完成事件、计时、进度及取消。不授权工具，不访问网络。

## R18 · Anthropic SSE 与 pause_turn 续段

对应 `AnthropicApi.kt:72–275,609–615,640–641`。使用 R15/R16 的字节分行、取消及首次对象通知，每一段有独立超时门。只处理合成数据，不连接服务，不生成用户消息，不执行工具。

| 来源事件或状态 | 行为 |
| --- | --- |
| message_start、message_delta | 起始用量读取输入、输出和读写缓存。增量只能更新可解析的最终输出数及 stop_reason，缺字段不清空原值。各段 5 个 Long 用量按 JVM 加法合并。 |
| content_block_start | 只对 tool_use 记录索引、ID 和名称。索引缺失或不可解析时用 0；不将块里的 input 作为额外分片。 |
| content_block_delta | text_delta 原样发送，不执行 Chat 标签提取；thinking_delta 每段最多存 131,072 个 UTF-16 单元，回调可见完整块。input_json_delta 按索引拼接，按首次出现顺序输出调用。 |
| message_stop | 结束一段并强制发最后一次进度。空参数回落 {}，不为流式空 ID 补值。无 message_stop 的非空前缀和原版忽略的 error 事件分别用 EndOfInput、reported_error 标明。 |
| pause_turn | 只交付本段 assistant 角色、可空正文和有序调用的借用视图，不重复附加旧段或推理，不追加人工 Continue。调用方显式决定是否续段；本步没有请求适配器。取消后拒绝续段。 |
| 最大次数 | 最多续 8 次，即最多 9 段。第 9 段仍暂停时沿用原版合并结果，但附加 PauseLimit；任一段缺终止符则标为 EndOfInput。不能把这类结果当作已完成的可执行请求。最终才判空，计时可跨段。 |

```sh
cargo test --locked --offline --test anthropic_sse
node tools/anthropic-sse-fixture.mjs "$TIANXUAN_V0460" | diff -u tests/fixtures/anthropic-sse.tsv -
```

Rust 1.85.1。3 个固定 Kotlin blob；[5 个合成输入](tests/fixtures/anthropic-sse.tsv)从原测试中的 23 个 data 事件提取，工具例改成 fixture_echo 和无副作用的合成文本，统一为 CRLF。逐字节回放并检查 2,550 个单切分位置。8 个测试还覆盖空中间段、原版两段用量、暂停上限、丢失终止帧、跨段推理计时、索引冲突、取消和回调失败。没有执行上游 JVM 或真实传输。

## R19 · 离线严格帧审计（独立增强）

不是 v0.46.0 的原有行为。针对 R16–R18 的兼容入口可返回无终止帧前缀、忽略某些显式错误及暂停耗尽等情况，另设 `provider_sse::audit::audit`。原有解析入口未改，审计既不替代也不调用它们。只读内存中的完整段切片（不是传输分块），无时钟、回调、网络、重试、API、工具或宿主动作。

| 层级 | 核对字段与边界 |
| --- | --- |
| 整体 | 协议是 Chat、Responses 或 Anthropic。空输入独立报告。前两者只允许 1 段，后者最多 9 段。超过上限仍保留每段诊断。 |
| 段 | 段号从 1 开始。记录首个终止种类、是否 pause_turn、无有效对象、缺终止帧、额外续段、缺续段及耗尽 8 次续段预算。只有上段同时暂停且以 message_stop 终止才接受续段。 |
| 帧 | 每个 LF / CRLF 物理行一条记录；Chat 首个 data 之前遇到以 { 或 [ 开头的 JSON 候选，将剩余字节合为一条。记录从 1 开始的行号、段内从 0 开始的半开字节区间、分类、问题列表。行尾不计入 SSE 行，整段 JSON 后缀包含其末尾空白。错误后继续核对。 |
| 问题 | 非 UTF-8、坏 JSON、非对象、不识别的行、Responses / Anthropic 缺事件类型、显式错误、未完成状态、异协议或重复终止、终止后数据分别标记。独立查看外层和 response.status；错误不能被后来的成功覆盖。输出不回显正文、参数、ID、请求头、错误说明或未知事件名。 |
| 终止 | Chat 接受 [DONE] 或完整 JSON 对象降级；Responses 认 response.completed；Anthropic 认 message_stop。未知对象不自动当作错误。只检查这些封装规则，不验证内容非空、参数合法性、事件字段完整性、工具权限或任务是否成功。 |

`framing_complete()` 不提供执行、授权或重试依据。整段输入的大小限制由调用方负责；该离线函数不调度异步取消，也没有将审计接入运行路径。未执行上游 JVM、真实传输或设备验收。

```sh
cargo test --locked --offline --test sse_audit
node tools/sse-audit-fixture.mjs | diff -u tests/fixtures/sse-audit.tsv -
```

Rust 1.85.1。脚本固定 R16–R18 三份合成输入的 SHA-256，独立重算 7+4+5 个场景的 [258 条逐帧坐标和类别](tests/fixtures/sse-audit.tsv)。7 个测试另含错误后继续诊断、混合协议与冲突状态、跨段上限、非 ASCII 坐标及末行无换行等回归。

## R20 · 历史消息顺序与工具结果来源

`ProviderClient.kt:728–811` 定义了 3 个数据类和 `sanitizeApiTranscript`。普通与流式入口分别在 1022、1056 行先整理历史，然后才选择协议。`ProviderToolVisibilityMatrixTest.kt:254–261` 也先整理再分流。此处只转换内存里的历史记录，不进行协议选择、请求组装、权限判断、网络发送或工具执行。

| 原字段 | Rust 对应与约束 |
| --- | --- |
| ApiMessage.role | role，必填；大小写敏感，只精确识别 assistant 和 tool。 |
| content | content，可空正文。仅转写异常结果时将 null 内容当空串。 |
| reasoning_content | reasoning_content，缺省 None；透传消息保持不变。 |
| tool_calls | tool_calls，缺省 None，区分 None 和 Some(空列表)。 |
| tool_call_id | tool_call_id，缺省 None；参与匹配前以空串代替 null，不 trim。 |
| imageUrls | image_urls，缺省空列表，保留顺序与重复项。 |
| ApiToolCall.id | id，必填；此函数不生成、清洗或截断 ID。 |
| type | r#type，默认 function；原有其他类型照传。 |
| function | function，嵌套必填对象。 |
| ApiFunctionCall.name | name，必填字符串，不触发工具查找。 |
| arguments | arguments，必填字符串；既不解析也不重新编码。 |

`transcript::sanitize_v0460` 借用透传行，只有补位和转写行需要新建。与旧版相同：

1. 每个带非空调用列表的 assistant 先结束上一组，再按首次出现顺序登记新 ID。重复调用仍留在原列表，但每个 ID 只待收一次。
2. 结果 ID 非空且尚在待收集合中，原样保留并移除对应 ID。空白串是有效匹配键；空串不匹配，即便待收集合包含空串。
3. 孤立、晚到、重复或无 ID 的 tool 转写为带原文前缀的 user 文本，其他字段回到默认值。此分支**不清空其余待收 ID**。
4. 其他角色、无调用的 assistant 和输入结束都会按首次出现顺序为缺失项补 tool 消息。补位只设 role、content 和 tool_call_id，不再次发起工具调用。

**旧版的邻接反例。** assistant(a,b,c) 后依次收到 a、重复 a、b。重复 a 被转写成 user，此时 b 与补位 c 在输出上已和原 assistant 隔开。R20 保留这个旧行为，没有声称原版总能修好。另增只读来源标记 Retained / MatchedTool / RewrittenTool / MissingTool（原输入下标、所属 assistant 下标、首个匹配调用下标，均从 0 起）；`detached_tool_indices` 单独报告输出中断开归属的结果下标。转写成 user 的工具输出不是用户指令，来源标记不能提供授权，未断开也不证明消息合法。

### 离线 JVM 差分

```sh
cargo test --locked --offline --test transcript
node tools/transcript-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/transcript.tsv -
```

使用 Rust 1.85.1、Node 24.24.0、OpenJDK 21、Gradle 9.5.0 的本地 lib 目录（Kotlin 编译器 2.3.20，不启动 Gradle）。脚本先固定 3 个 Kotlin Git blob 及 8 个 jar 的摘要，再隔离编译未改的 DTO 和原函数。原 6 个 TranscriptSanitizerTest 测试体以本地断言和记录包装器运行，不依赖 JUnit；并调用原测试的邻接谓词检查全部有界序列。没有构建或运行整个应用、可见性矩阵的模拟 HTTP 或实际模型。

[固定差分记录](tests/fixtures/transcript.tsv)逐项保留 6 例全部输入、输出、11 个合成消息和矩阵摘要。长度 0 到 4，按输入列表顺序逐层枚举全部 1、11、121、1,331、14,641 条序列，共 16,105 条。每个长度按顺序对完整输出字段数组的 UTF-8 JSON 加 LF 求 SHA-256。Rust 与 JVM 各长度摘要一致，按旧版邻接断言失败的序列数分别为 0、0、9、222、3,724，合计 3,955。**只代表该有限输入空间，不是生产出错率。** 7 个 Rust 测试还核对借用语义、重写默认值、空/空白 ID、跨组重置和断开下标。

## R21 · 严格历史投影审查（独立增强）

`transcript::review::inspect` 输入**原始历史**，不能先接 R20 的改写输出。R20 保持原行为；R21 只给出与输入逐行对应的分类和调用问题下标，既不改存量记录，也不构造发给模型的消息。调用方不能静默丢弃待审记录。代码没有把结果转换成 system 或 user，也不创建占位结果，不请求模型，不授权或执行任何工具。

| 对象 | 规则 |
| --- | --- |
| 非工具行 | 仅精确的 assistant 且调用列表非空时开启新组。其他行记为 Other，同时结束前一组。既不相信角色来源，也不校验其他消息字段。 |
| 调用 | 在组内按原 ID 精确匹配，不 trim。空串或 JVM 纯空白、重复 ID、缺结果、同一 ID 有多个结果分别标记。重复调用记录首次调用位置，多结果记录前两个结果位置；每一条额外结果都有独立记录。 |
| 结果 | 只接受紧随调用组的连续 tool 行。无 ID、纯空白、无归属、未知 ID 或重复结果原位标为 HoldResult。无归属结果不越过用户或其他非工具行归并。 |
| 异常组 | 存在调用问题时，整组 assistant 为 HoldGroup，已匹配成员为 HoldMember。其余问题结果仍保留各自原因。即使两个结果内容相同，也不擅自选首条或末条。 |
| 完整组 | 记录 CompleteGroup 和 Matched，保留输入顺序及关联下标。额外孤立结果不使其变成用户消息，仍将整体标记为需要审查。 |

全部下标从 0 起。报告里没有原始文本、参数、ID 或图片。审查只覆盖历史调用与结果的邻接、唯一和完备性，不校验角色真实性、参数或内容合法性，不证明工具获批或任务完成，未接入运行路径。

```sh
cargo test --locked --offline --test transcript review::
```

Rust 1.85.1，6 个新增测试。复用 R20 的 11 个输入元素，遍历 16,105 个长度 0–4 的序列，与另一种逐行等待集合算法核对。15,970 条被标为待审，其中包括全部 3,955 条旧断开反例。测试端取非待审行形成的子序列均再次通过结构核对、旧邻接谓词和重复审查。此有界合成集有意包含大量异常输入，不是生产发生率；不表示已自动修复或发送。
