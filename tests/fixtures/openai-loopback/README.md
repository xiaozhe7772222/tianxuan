# 天玄 · 合成模型接口验收夹具

这是独立的 Node.js 测试服务，不参与 APK 打包，不是模型实现。它只监听 `127.0.0.1` 的系统随机端口，不读取用户配置，不调用真实服务，不执行模型返回的工具。只用合成提示、合成资料和空密钥；若测试端强制要求密钥，只填 `tx-fixture-only`。不要把真实凭据或真实工作区传给它。请求不写磁盘，计数仅以固定接口名为键。

## 运行

在本目录用 Node.js 22+（本轮验证：24.24.0）运行；无需 npm install。

```sh
node --test fixture.test.mjs
node server.mjs --list
node server.mjs ok
```

最后一条在标准输出写一行 JSON，包含 `baseUrl`、`model`、`embeddingModel` 和 `scenario`，随后等待请求。把输出的 **完整 baseUrl（含 /v1）** 配为测试端地址。用 Ctrl+C 或 SIGTERM 结束；不需要固定端口。也可在 Node 测试中调用 `await startFixture('ok')`，在 `finally` 中 `await fixture.close()`。若单条请求需要不同场景，加 `X-Tianxuan-Scenario` 头。固定路由，不接受查询参数、代理地址或跨浏览器 Origin。请求 JSON 最大 64 KiB，最多 64 个嵌入输入。

## 协议与判定

| 入口 | 合成输入 | 预期 |
|---|---|---|
| GET /v1/models | 无请求体 | 默认返回含重复及非对话模型的 data；客户端应得到 tx-synthetic-chat、tx-synthetic-chat-plus |
| POST /v1/chat/completions | `{"model":"tx-synthetic-chat","messages":[{"role":"user","content":"Reply with OK"}],"stream":true}` | SSE 正文、推理、usage 与 [DONE]；stream=false 为完整 JSON |
| POST /v1/responses | `{"model":"tx-synthetic-chat","input":"synthetic","stream":true}` | response.* 增量，以 response.completed 为完成依据；亦可用 input 数组和非流式 JSON |
| POST /v1/embeddings | `{"model":"tx-synthetic-embedding","input":["alpha","beta"]}` | 按 index 还原合成三维向量；只验证传输、索引、条数与维度，不测真实语义质量 |

场景可在启动时选择，也可按请求覆盖。每种场景请使用对应入口；未列出的组合不是验收断言。

- **目录解析**：`ok`、`alternate`（models/name 或 model）、`empty`、`html`、`malformed`、`non-object`、`bad-shape`。错误中不得保留测试标记、正文或底层异常。
- **边界**：GET /models；`probe-limit`、`probe-over` 分别为连接测试 2 MiB、2 MiB + 1；`catalog-limit`、`catalog-over` 分别为刷新目录 4 MiB、4 MiB + 1。任一加 `-chunked` 即无 Content-Length 的分块版本。上限内含合法 JSON，超限仅多一字节；`oversize-401` 必须保留真实状态 401。
- **错误与取消**：`http-400`、`http-401`、`http-402`、`http-403`、`http-404`、`http-429`、`http-500`、`http-503`。429/503 带 Retry-After: 1。忽略正文中的伪状态 418。`disconnect` 在发头前断开；`hold` 发头后等待客户端主动取消，有 15 秒保护超时。
- **流式对话**：`ok`、`think`（拆分标签）、`json-fallback`（请求流但收到 JSON）、`reject-stream-options`（只有请求携带 stream_options 时返回 400，客户端显式移除此字段后再试一次）、`tool-no-index`（无 index 的续片）。后四个场景针对 Chat Completions。
- **Chat 与 Responses**：`tool` 返回两条无执行能力的 fixture_echo 调用。测试只解析参数和调用 ID，不连接工具执行器。`incomplete` 刻意不发终止事件；`failed` 在流内返回合成错误。独立解码器把两者都判为未成功。
- **向量**：`embedding-reversed`、`embedding-missing`、`embedding-mixed` 分别覆盖乱序、漏项、维度不齐；传两个以上输入。

## 范围和证据

`payloads.mjs` 构造固定数据；`server.mjs` 实现回环 HTTP；`oracle.mjs` 是仅供测试的独立解析器；`fixture.test.mjs` 经真实回环套接字取回字节，重新按 1 至 7 字节分片并校验 UTF-8、SSE、工具回执、错误安全及边界。测试明确区分客户端自行重试与服务端返回；未模拟真实模型推理、计费或性能。

对照基线 [v0.46.0 / 4fd6a50](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)：

- [模型目录](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/tools/src/main/java/top/wkbin/tianxuan/core/tools/AgentModelDiscovery.kt)、[连接测试](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/tools/src/main/java/top/wkbin/tianxuan/core/tools/AgentModelConnectionTester.kt)
- [Chat](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/harness/src/main/java/top/wkbin/tianxuan/harness/ProviderClient.kt)、[Responses](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/harness/src/main/java/top/wkbin/tianxuan/harness/ResponsesApi.kt)、[向量](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/harness/src/main/java/top/wkbin/tianxuan/harness/knowledge/EmbeddingClient.kt)

本测试的通过只证明夹具和独立测试解析器一致，**不证明**原版 Kotlin、迁移版 Rust/Flutter、APK 或平板通过。待被测客户端就绪后，使用相同场景从实际入口发起请求，单独记录其结果；未发送真实请求的场景不可计为应用通过。
