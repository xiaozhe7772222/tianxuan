# 会话请求组装边界

## R43 · 已读设置与模型字段 → 预折叠输入

基线为 v0.46.0 的 `harness/.../session/ApiContextAssembler.kt`（`3c09686dd9ab654b5ae4347c2823124d88d1c2ac`，下称 A）。**本步是 Rust 库内的输入接口，不是 APK 的会话实现。** R43 对应的 APK 联调边界仍只有最小 `task_transition`；此处未增加 Android、JNI、Flutter 或 Dart 入口，也没有调用模型、访问设备或读写实际设置和历史。

[`session::assembler`](src/session/assembler.rs) 的 `prepare_assembly(model, reads)` 返回 `Result<Prepared, InputError>`。成功才有 `Prepared.pre_fold`，其类型就是 [R32](src/context/pre_fold.rs) 的 `Inputs`，无需再复制映射。它**不选择知识库或普通会话路线**。只有宿主确定为普通路线且检查取消后，才可把该值交给 `pre_fold::plan_v0460`；另需已选择的历史、适配后的系统文本、已有摘要和有序召回块。本步测试只用合成历史和空附加层。

### 输入、顺序与取消

- `ModelSlice` 只借用 `provider`、`model` 两个标识，输出不带原始标识。其余六个字段是 `toolCallMode`（默认 Native）、`contextTokens`、`compactionKeepRecentTokens`、`compactionReserveTokens`（三者默认空）、`pureChatMode`（默认 false）、`visionEnabled`（默认 true）。后两项压缩覆盖保留原有可空有符号值；视觉开关仅透传。
- `ProviderClient.kt:578–630、661` 的 24 个模型构造字段在[固定清单](tests/fixtures/assembly.tsv)中分成 8 个输入和 16 个不接入项。`name` 到 A131 的构建器阶段才用；地址、鉴权、限速、服务协议、生成参数、推理、动态工具、请求头、Responses 与缓存选项不进此接口。排除项只记录公开字段名与位置，不带字段值。
- `PreferenceReads` 要求宿主提供已经观察到的三项状态。`Value` 包含数据源自己给出的缺省值；`Failed` 才表示读取异常。两者即使得到相同数字也有不同的 `Origin`。`Unread` 表示未读，不得假装为普通失败。输入和错误都不携带异常原文。
- A59–76 的三次 `runCatching` 会把抛出的取消异常也回退为默认值。`inspect_preferences_v0460` 只用于对照旧数值，标记 `LegacyCancellationDefault`；不返回可直接传给 R32 的 `Inputs`。**严格入口是新增的安全差异**：`prepare_assembly` 按原顺序遇到 `Cancelled` 或 `Unread` 即返回带设置名的错误，后面不必伪造值。两者都不能替代宿主真正的协程取消检查。

| A 行 | 先后与来源 | 规则 |
| --- | --- | --- |
| 59 | `contextCompactionEnabled`，PreferenceFacades:166，SettingsDataStore:667 | 异常默认 true；关闭时 R32 跳过旧结果截断和折叠边界计算。 |
| 62–63 | `contextFoldingRatioPercent`，173、723 | 异常默认 100。原样传递，实际计算折叠线时才钳比例。 |
| 65–70 | `contextBudgetTokens`，172、713 | 异常默认 128,000。即使模型已声明窗口也先求值。R25 按声明、模型、厂商、全局值依序选择，再钳到 1 至 2,000,000；不套用设置写入时的 4,000 下限。 |
| 71–76 | `pureChatMode`、`toolCallMode` | 纯聊天强制 Disabled。非纯聊天的 Native、JsonText 都预留 6,700，Disabled 为 0。依实际常量，不采用本处旧注释中的 5,600。协议模式不是执行许可。 |

### 组装器剩余边界与缺口

A40–49 的 7 个依赖是压缩管理、设置、系统文本构建、会话树、召回、审批仓库和可空知识管理器。A50–58 的 7 个参数是 `sessId`、`model`、`workspacePath`、`projectTypeOverride`、`thinkingMode`、`sessionRunMode` 和 `onKnowledgeSources`。前述清单逐项保存类型和默认表达式。本步不构造这些对象，只接受最小模型字段与设置观察值。原 `thinkingMode` 在 A 中仅有声明；不能推断它改变了这里的分支。

| 旧源范围 | 已有纯计算、仍缺少的宿主行为 |
| --- | --- |
| HarnessProviderRunner:108–119、129、291 | 首次及再次组装传入相应请求模型。知识来源回调另检查请求模型的工具模式必须禁用。未接重试、回调或网络。 |
| A78–86 | 读取压缩投影、取末个用户行。显式知识引用先拒绝带图片的输入，再单独投影并提前返回。不能从普通历史折叠接口绕过这一判断；未接检索与文档数据。 |
| A88–113 | 非纯聊天且最新用户行无冻结召回块才计算。工作区标识先裁空白再去尾斜线；选择器取消向上抛出，其他异常作空块。非空且会话树确实追加成功才更新映射。未接持久化、锁、计划或记忆。路径字符串不等于文件访问许可。 |
| A115–145 | 按顺序取所有用户文本。非纯聊天先选会话运行模式，缺失才读全局默认，原异常回落 BUILD；此处未把它变成运行许可。构建器另用工作区、工具模式、会话、项目类型、模型标识与名称。R33 只做预算适配。旧实现将非空主提示置于前面，本步不生成系统消息。 |
| A146–173 | R31 与 R32 先处理旧结果，再按完整提示、摘要层和一次性估算的召回开销定保留起点。本步把三项设置、工具预留及两项模型覆盖交给 R32 做真实 Rust 函数间对照；未调用实际提示或压缩仓库。 |
| A174–199 | 正起点触发压缩。`SummaryRequestContext` 的 6 个字段包括已投影前缀；压缩返回原始保留段后还要重做旧结果投影。`CompactedContext` 的摘要、消息、分支摘要、召回映射、源序号水位及计算属性 `summaryLayer` 单列登记。未实现摘要模型、锁内重读、并发水位或落库。 |
| A200–217 | R34 处理保留段巨型用户行；此处折叠线取新摘要层，但仍用 A139 已算的召回开销。未将覆盖层写回历史。 |
| A218–247 | 关闭压缩也会走两次图像缩小及两层字节预算。R36、37 只给编辑计划，R24 只做历史协议投影。旧源的非空白摘要层和切轮桥分别以 system、user 形式放在投影列表外；末次字节治理只作用于该投影列表。此处不把摘要或桥接文字升级为指令、真实用户请求或授权，也未实现图像编解码。 |
| A250–258 | R31 已按调用 ID 取最后一条详情，自定义工具名优先。桥接触发要同时有非空白摘要、非空投影和非 user 首行。不把 ID、工具名或历史输出当成权限。 |

### 离线核验

```sh
cargo test --locked --offline --test assembly
cargo test --locked --offline --doc
node tools/assembly-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/assembly.tsv -
```

固定 A59–76 和 A159–173 的原语句、实际预算函数与 8 个模型字段。用同步 `first()` 替身按开关、比例、预算的次序返回值或抛模拟异常；这不是实际 Flow、协程调度或设备取消测试。10 套模型 × 6 套偏好 × 2 个纯聊天状态 × 3 种工具模式 × 27 种读取状态，共 9,720 次旧数值对照。211 个去重结果按每条输入的独立索引还原。严格路径中 6,840 组遇取消停止，余下 2,880 组交给 R32 并对照原保留起点。另测含未读状态的 64 种组合。未把旧取消路径的后续动作接入 Rust。

`ApiContextAssemblerTest.kt`（`7e8ee37fa2e14441198247e31400e75024fc701b`）的 30 个测试只登记名称和位置，全部标为 `not-run`。其应用环境、Room、资源、仓库、工具注册、工作目录和提示构建依赖并未启动。本步的 7 项 Rust 集成测试和 1 项示例测试不等同于这些 Android 测试。
