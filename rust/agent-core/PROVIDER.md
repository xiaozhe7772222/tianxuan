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
