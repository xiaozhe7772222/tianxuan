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

## R44 · 输入路线：只看最后一条用户行

[`session::route`](src/session/route.rs) 接收已投影的有序 `HarnessMessage` 切片，不读取会话树。`route_prepared(prepare_assembly(model, reads), rows)` 先原样返回 R43 的未读或取消错误；成功才判断本次快照。结果不带输入、历史、引用原文、消息 ID、附件位置或原始模型标识。仅 `ordinary()` 为 `Some` 时可取上一阶段的数值元数据。本阶段不冻结历史，也不证明另一次调用的历史相同；只要快照改变，就须重新判定。

### 旧分支与新增诊断

A78–79 的历史获取仍由宿主负责。A80–84 按列表顺序找最后一条 `UserMessage`；不按 ID、时间或最后一条任意类型消息选择。`KnowledgeRetrieval.kt:18`（`84c48bec79435c368c25f3acea80a5d6093cf403`）使用 Kotlin `trimStart()` 后大小写敏感的 ASCII `@kb:` 前缀。助手文本、工具调用、工具结果、技能建议、能力事件、模型切换都不能触发，其他用户行也不能覆盖最后的用户行。

| 顺序码 | `InputRoute` | 条件 | `legacy_branch()` 对应旧行为 |
| --- | --- | --- | --- |
| E | EmptyHistory | 没有行 | Continue |
| N | NoUserMessage | 有行但没有用户行 | Continue |
| B | BlankUser | 最后用户文本全空白，且无图片 | Continue |
| O | Ordinary | 其他非显式引用，包括空白文本加图片 | Continue |
| K | KnowledgeRequested | 显式引用，图片列表空 | Knowledge |
| I | KnowledgeImageConflict | 显式引用，图片列表非空，即便条目是空字符串 | RejectImages |

**E、N、B 是新增的诊断和暂停条件，旧 Kotlin 只会继续。** 只有 O 交给普通分支。K 是请求信号，不代表文档存在、选择器有效、问题非空或能够查询。单独的前缀、缺引号和重复引用也不回落 O。I 对应旧 `require` 拒绝，不是移除图片后继续。此步不根据纯聊天、工具模式、视觉或压缩开关放宽任何路线。

- `HarnessProviderRunner.kt:56–61、116`（`da1c51d425db47b4443b9b4e2faecb7a89e3f108`）在另一快照上取得有效模型，并在来源回调检查工具模式。`KnowledgeTurn.kt:27–29`（`7a430bf9c890b2572571214279024d744571cf18`）对显式请求禁用工具、清空动态工具。以上只校验固定源码位置，不复制模型，也不把工具禁用状态当作会话身份或并发一致性的证明。
- A85 与 `KnowledgeTurn.kt:31–40` 之后的独立投影、管理器检查、选择器与问题验证、检索、引用和回调未接。A88 之后的普通召回、系统提示与持久化亦未接。R43 → R44 → R32 的组合测试只在纯合成普通历史上验证保留起点，并非完整组装；不执行工具，不请求模型，未改变 APK 接入范围。

### 离线核验

```sh
cargo test --locked --offline --test route
node tools/route-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/route.tsv -
```

[夹具](tests/fixtures/route.tsv)编译固定 DTO、A80–84 和 `requested` 原实现，在 A85 前截断。旧分支 K、I 直接取自前缀命中与附件异常；E、N、B、O 是夹具在旧 Continue 上追加的细分标签。只保存合成输入的摘要、类别、计数、轴顺序和逐项结果，不导出消息文本。

- 7 类、15 个合成行，长度 0 至 4 的所有有序可重复排列，合计 54,241 组；E/N/B/O/K/I 为 1 / 1,554 / 11,708 / 17,562 / 11,708 / 11,708。每组直接消费 R43 输出并逐项比对分支，不是只看计数。
- 12 个前缀 × 9 个标记 × 6 个后缀 × 3 种图片数量，合计 1,944 组；依次为 0 / 0 / 12 / 1,698 / 78 / 156。另枚举 `@kb:` 前单个 Unicode 标量的 1,112,064 种情况，逐项核对 28 个被裁去的前导空白；Rust `str` 不表示孤立 UTF-16 代理项。
- [7 项 Rust 测试](tests/route.rs)另覆盖上游错误优先、模式组合、重复 ID 与时间、非用户尾行、输入不变、普通历史接入 R32。固定域内的对照不等于任意文本、真实 Android 会话或并发切换已验证。

## R45 · 普通输入的召回冻结观察门

[`session::recall::check_recall`](src/session/recall.rs) 直接接 `route_prepared(...)` 的结果和一份 `RecallObservations`，**只核对旧流程会如何处理已观察到的状态**。不接收会话、消息标识、工作区路径、召回块、记忆或计划内容，不调用选择器、仓库、工具或模型，也不生成提示。它不发起下一步操作。`Checked` 中仅有 R43 数值元数据和本次判断，不携带任何块、存储证明或执行权限。

| 旧源 | 观察值 → 结果 |
| --- | --- |
| A93 | 纯聊天 → `PureChat`，三项观察都应未读。旧分支跳过新增，不会主动清空已有映射；A139、A234 后续仍引用映射。 |
| A94–95 | R44 普通路线保证存在最新用户行。`latest_key_present` 表示同一快照中该 ID 是否是映射的键，**不判断值是否为空**。存在 → `ExistingKey`，跳过后两项。不能用旧轮、别的分支或另一次读取代替。 |
| A96–106 | 缺键才观察 `selector`。选择器对外抛出取消 → `Cancelled(Selector)`；其他抛错被旧代码当空块处理，Rust 保留 `SelectorFailed` 诊断。正常返回由宿主按 Kotlin `isBlank` 预分类，空白 → `BlankBlock`。这两类都不应出现追加结果。 |
| A107 | 仅非空块才观察 `append`。返回 false → `AppendReturnedFalse`。返回 true → `AppendReturnedTrue`。若异常直接逃出追加调用，A107 没有捕获，Rust 分别停止为 `Failed(Append)` 或 `Cancelled(Append)`，不能当成 false。 |
| A108–113 | 仅返回 true 的分支在旧实现里复制 `compactedContext`，用“原映射 + 当前用户 ID 对应的原块”更新局部映射。Rust 只报告这一分支，不接收或复制该映射。 |

**额外的 Rust 检查**：R43 的错误优先，R44 的五种非普通路线不能继续。宿主对未经过的阶段必须传 `Unread`；需要却没有观察值时返回 `Unread(stage)`，跳过的阶段却传入结果时返回 `Unexpected(stage)`。已遇到的错误优先。A95 的键查询是普通 Map 成员判断，成员观察失败或取消是额外的输入错误，不是旧代码新发起的数据库读取。任何一次成功都不改变下一次判断；更换快照须重新取得三项事实。这里无法核实快照归属或发现宿主隐瞒的取消。

### 什么不算持久化

- `AppendReturnedTrue` 只表示**报告了 true**。本步只有合成替身，未写入或回读任何会话树。已有键也仅是快照观察，并不证明块非空、版本一致、跨重启可读或并发下只写一次。未经真实仓库和对应分支的回读验证，不能据此称持久化成功。false、空白、未读或异常都不能当作新增块已确认。
- `SessionTreeStore.kt:118–141`（`61c65557f11e40f008e46f90356378a19055a9a5`）在锁内用 `runCatching` 包裹建 lane 与追加，若内部异常已转为 false，布尔值本身无法区分原因，甚至可能掩盖取消。`MemoryRecallSelector.kt:38–49、64–71、82–85`（`ddc51a8d84aa4a2a2cc17a522acd44193681d87b`）的内部读也有异常回退；A102 能重抛的是实际逃出选择器的取消。宿主仍须独立检查协程取消。
- `CompactionModels.kt:59–86`（`b8d3d9a73e1e2a42f8db48c9f753134180473f93`）声明快照。`CompactionManager.kt:301–308`（`be2004441405ca5b6104a81a6d92158c1030958c`）按条目类型及非空白用户标识取映射。本步未接原始条目、锁、分支、幂等、序号、水位、合并计划与记忆或回读。没有把背景资料升级为系统指令、用户授权或真实操作。

### 离线核验

```sh
cargo test --locked --offline --test recall
node tools/recall-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/recall.tsv -
```

[固定 JVM 夹具](tests/fixtures/recall.tsv)编译 A93–113 原语句及公开 DTO。选择与追加均为同步合成替身。测试检查 A98–100 的工作区字符串处理和会话、用户文本传参，A107 的会话、用户键、原块传参，以及局部映射是否按原值复制；这些只在 JVM 合成材料内核对，Rust 不接这些字符串。真实选择器、会话树和压缩管理器仅校验固定源位置，不编译运行。

- 2 种纯聊天状态 × 3 套普通历史 × 8 种键映射 × 10 种选择器情况 × 4 种追加结果 = 1,920 组。每组记录实际经过的阶段数与结果。深度 0/1/2/3 各 960/480/288/192 次，未经过的项绝不伪造读取。结果 P/E/S/B/C/N/T/F/X 依次为纯聊天、已有键、选择器普通异常、空白、选择器取消、追加 false、追加 true、追加抛错、追加取消，分别 960/480/48/192/48/48/48/48/48 次。
- [7 项 Rust 测试](tests/recall.rs)逐组核对，并另枚举 2 × 5 × 5 × 5 = 250 种观察组合，仅 6 种能给出成功诊断。成功诊断不等于成功写入。另测错误优先、未读与矛盾记录、全体非普通路线、下一次不推定冻结，以及 R43 → R44 → R45 → R32 空块分支。
- `ApiContextAssemblerTest.kt:353、373、406、421、432、444` 的应用级召回与计划测试仍为 `not-run`。未改变 APK 接入范围。

## R46 · 一次普通路线预计算

[`session::ordinary::preview_ordinary`](src/session/ordinary.rs) 把 R43 的 `model + preferences`、R44 的 `messages`、R45 的 `recall` 接入**同一个纯函数**，只在三段都通过后检查 `intent`。所有输入必须是调用方同一份未变快照；本接口无法验证快照来源。结果不借用历史或保留原始 ID、文本、路径、模型标识或任何存储句柄。

| 顺序 | 停止条件 | 通过后意味着什么 |
| --- | --- | --- |
| `prepare_assembly` | `Stop::Earlier(Preparation(...))`：设置未读或取消，保留首个出错的设置名 | 普通读失败按旧规则给缺省值和来源。 |
| `route_prepared` | `Earlier(NotOrdinary(...))`：空历史、无用户行、无图空白、显式知识引用、知识引用与图片冲突 | 仅普通输入进入下一门。知识专路不是普通路的降级选项。 |
| `check_recall` | `Earlier(...)`：R45 的取消、未读、抛错、矛盾观察 | 仅保留六种可接受观察结果之一；没有执行或确认写入。 |
| A118–122 | 应读而未读 → `GlobalUnread`；实际到达的全局读取取消 → `GlobalCancelled`；不应读却带结果 → `UnexpectedGlobal` | 保留 `IntentTag` 来源和旧标签。上述错误不会覆盖更早的停止原因。 |

**成功也只得到 `OrdinaryPreview`**：`prepared()` 是数值和协议元数据，`recall()` 是召回诊断，`intent()` 是旧运行意图的标签来源。`prepared().pre_fold` 是 R32 的输入，不是已算完的保留起点。适配后的系统文本、摘要层、有序召回块仍须独立提供；没有默认将缺失层按零开销计算。

A118 纯聊天不读取意图，旧标签为空。否则会话参数只要不是 null 就具有优先级，空字符串、大小写差异和额外空白都不触发全局回落。只有 null 才检查全局。`RunMode.kt:12–20`（`22b5a7da1ee6b3498cd928c2967cc5853727868e`）严格匹配 `plan` 和 `build`；`AgentApprovalEntity.kt:51、100、143`（`124eb89f64f425d7cb023fb44e5eb1faba059ee7`）在缺少设置行时向 `fromId` 传 null。未知会话、未知全局、全局缺行、全局普通错误在历史标签中均为 BUILD，但 `IntentTag` 分开保留原因。旧 `runCatching` 会把全局读取取消也视为 BUILD，严格入口明确停止。**历史标签不改变审批、规划约束、执行权限或工作区边界。** 没有运行 A116 用户文本汇总、A123 的真实提示构建、知识检索、模型、工具、数据库、JNI 或 APK。

### 离线核验

```sh
cargo test --locked --offline --test ordinary
node tools/ordinary-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/ordinary.tsv -
```

- [组合测试](tests/ordinary.rs)将单入口逐项与原三个 Rust 阶段直连结果比较。64 种设置状态 × 2 种纯聊天状态 × 6 种输入类别 × 125 种召回状态 = 96,000 组，固定会话标签为 `plan`。在设置、路线、召回门分别停止 84,000、10,000、1,952 组；其余 48 组仅产出预计算。不是 96,000 次 JVM 或 APK 运行。
- [合成 JVM 夹具](tests/fixtures/ordinary.tsv)只编译固定 `RunMode`、原 `currentRunMode` 单行与 A118–122、133–135；A123–132 被 `runMode.name` 替代，数据源仅返回本地合成值或抛错。2 × 16 个会话值 × 18 个全局情况，共 576 组，实际到达模拟读取 18 次。按纯聊天条件接到 6 种成功召回轨迹及 3 套普通历史，得到 5,184 次 Rust 比较：5,169 次有预计算、15 次旧取消回退改为停止。另核验错误优先、全局观测矛盾、合成输入离开作用域以及显式传递不同开销给 R32。
- `ApiContextAssemblerTest.kt:461、475` 的实际提示与数据库测试仍为 `not-run`。不据此声称已在真实应用中验证。

## R47 · 同一份普通输入的三层开销与保留起点

[`session::fold::preview_fold(input, layers)`](src/session/fold.rs) 在一次调用内用 R46 检查普通路线，向 R33 传递该次预算，再把适配结果、原有摘要层、有序召回值和刚检查过的同一消息切片交给 R32。没有第二次获取历史或改写原行。**只输出数值、状态和来源，不返回历史、适配文本或旧结果替换正文。** 保留起点大于零也不执行压缩。这里的 token 是本地历史估算，不是供应商计费、请求保证或硬上限。

### 缺层与语义

- R46 的停止原因优先。其后按 `raw_system`、`ordered_recall`、`summary` 核对三层，未读、失败、取消按层分别报错。即使关闭压缩，仍要求完整快照。显式空切片 `Value(&[])` 可以表示已观测的空层；任何缺失都不自动补为空。原 Kotlin 直接访问对象字段，**这组完整性检查是 Rust 新增的输入约束**。
- A118–135 的纯聊天分支只产生空字符串，因此它的系统层必须显式为空，不能用非空白或仅含空白的非空文本代替。纯聊天不代表历史召回或摘要开销为零。
- A95 有键或 A107 报告追加成功时，有序映射必须至少有一个值。前者允许旧值为空。后者在 A109 给缺失键追加新值，按原映射顺序最后一个值必须非空白。其余状态仍可携带旧轮的既有值。只提供值，无法核实键、分支归属、事务或写入结果。
- A136 用 R33 按原 UTF-16 单元适配，错误保留 `FitError`。A139 的召回值按插入顺序以换行连接，仅估算一次。A152–154 在压缩开启时才作 R31 只读替换。A159–173 用适配后的系统文本、摘要和召回估算之和选保留起点；压缩关闭时仍记录适配结果及召回估算，总开销和边界为 `None`，替换数与起点为 0。算术回绕标志透传，不能把回绕值当作可靠限额。
- 不执行 A123 提示构建、A141–144 消息创建或 A174 之后的压缩链。不读取实际文本、历史、记忆、文件、附件、数据库或设备；工具相关行只是固定合成 DTO，不分发工具、模型或网络请求。未改变 APK。

### 离线核验

```sh
cargo test --locked --offline --test fold_preview
node tools/fold-preview-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/fold-preview.tsv -
```

[原源对照](tools/fold-preview-fixture.mjs)仅编译 A136、139、152–154、159–173、250–253、相应纯计算和 DTO。原 A123–135 的输出由惰性合成单元提供；A141–144、174 以后未运行。测试通过带长度前缀的 UTF-16 大端单元摘要校验十套合成层，包含代理对切分，不用 UTF-8 替换孤立代理项。原文和替换文本不进入[结果表](tests/fixtures/fold-preview.tsv)。

- 12 组配置 × 10 套合成层 × 8 份合成历史，共 960 组逐项比较适配分支、单元长度、召回估算、总开销、替换数、保留起点及工具预留。384 组空白、264 组原样保留、312 组截断；160 组关闭压缩。500 组有投影替换，413 组保留起点大于零，后两项可重叠。
- [7 项 Rust 测试](tests/fold_preview.rs)另覆盖 6 条有效召回轨迹 × 2 个压缩开关 × 每层 4 种观察状态，共 768 组；仅 12 组快照完整。另核实空映射、异常前序、纯聊天、关闭压缩、适配前后的开销差异及临时输入释放。未启动 Android 或真实服务。

## R48 · 保留窗口的观察门，不运行压缩

[`session::window::preview_window(input, layers, returned)`](src/session/window.rs) 直接复用 R47 的一次计算。第三项是调用方在 A193 观察到的**原始消息列表**或明确的未读、抛错、取消状态。不是完整 `CompactedContext`，没有摘要、召回映射、分支、水位或持久化证明。**返回一组行不等于生成了新摘要、机械回退成功或写入成功。** 不按原历史切片推断返回内容，不根据数量变化判断成功。

| 位置 | 决定与边界 |
| --- | --- |
| R47 之前 | 原停止原因优先。即使提供了返回切片，也不能绕过路线、取消、召回或缺层检查。 |
| A174 起点为 0 | 不应有调用结果。`Unread` → `Initial`，沿用已有投影行数和替换数。此时 `replay_prefix_rows=None`；不是发起了一次长度为 0 的重放。给出返回值、失败或取消等不相符的观察 → `UnexpectedObservation`。 |
| A174 起点大于 0 | 不允许把 `Unread` 当空窗口；`Failed` 与 `Cancelled` 分别停止，不回退旧历史。仅 `Value(rows)` → `ObservedReturn`。允许明确返回空、原样、变短或变长的列表。这里的异常指对外抛出，不能据此判断内部是否尝试过某种回退。 |
| A178–192 | Rust 仅报告 `msgs.take(computedKeepFromIndex)` 的行数，不构造 `SummaryRequestContext`、重放内容或请求。对同一快照使用 R47 取得的预算与起点，不重新选择折叠线。 |
| A193–199 | 完全以已观察的返回行为准。启用压缩时按其自身的调用详情、最后一条用户行和受保护的结果 ID 重新作只读投影，只保留行数、替换数及初始 R47 诊断。没有重用旧详情或改写原行。 |

要求观察结果和实际分支相符是新增的 Rust 检查。没有启动真实压缩管理器、会话树、锁、并发重读、摘要模型、工具、存储、网络或 APK。无法验证新旧快照归属相同，也不能把返回窗口当作新的用户授权。止于 A199，未执行 A200 以后步骤。

### 离线核验

```sh
cargo test --locked --offline --test window
node tools/observed-window-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/window.tsv -
```

[固定 JVM 夹具](tools/observed-window-fixture.mjs)编译 A136、139、152–154、159–173、174–199 和 250–253 的原语句及所需纯计算。A178 的接收者是本地替身，按固定情况返回原对象、其他合成行或抛错。`Snapshot` 和 `SummaryRequestContext` 是最小合成记录，不是实际管理器或完整存储模型。替身核验传入的会话占位值、原快照、起点、模型字段对象，以及 A184–190 的适配后系统文本、旧摘要层、工具协议、视觉开关、召回映射、投影前缀六项。在 JVM 中核对字段不代表 Rust 已经实现摘要请求。[结果表](tests/fixtures/window.tsv)只保存合成配置、样本索引、分支和数字。

- 9 套配置 × 8 份初始历史 × 10 种模拟返回情况 = 720 组。360 组未进入分支，288 组观察到列表，36 组抛错，36 组取消。每次未进入的情况都按未观察处理，不能把未运行的模拟情况计为实际返回。
- [7 项 Rust 测试](tests/window.rs)另覆盖正起点缺失、零起点虚假返回、同 ID 不同调用详情、重复结果 ID 保护、无用户返回、先前错误优先、输入不变及输出不借用临时历史。未在设备或真实压缩环境验证。

## R49 · 返回窗口的本地预算

[`session::retained::preview_retained(input, layers, returned)`](src/session/retained.rs) 把 A200–217 接到 R48 的返回窗口。`FoldParts` 与 `window_parts` 仅在 Rust 会话模块内传递已适配的系统层和已处理旧结果的窗口，R47、R48 的公开入口仍只返回原来的诊断。没有把原始行二次截断，也不返回任意一层文本。

- **摘要层随窗口变化，召回开销不变。** A174 未进入时，必须用 `Unread` 表示没有返回观察，使用原摘要。进入时，`Value(ReturnedWindow)` 同时带已观察到的原始行和该次返回的摘要层。即使行没有变化或返回空列表，也不能猜测摘要未变。`Value(&[])` 是明确的空摘要；未读、失败、取消分别停止。先前的 R48 错误优先。要求明确观察是新增检查，无法核实两个字段的来源或写入结果。
- A200 关闭压缩时，`impact=None`，不是已执行且零开销。A210–212 严格按顺序相加：A136 适配后的系统层估算、当前窗口的摘要层估算、**A139 已经计算的原召回估算**。不从返回窗口重新计算召回值，也不把原摘要开销重复计入。
- A207–215 用 R28 的 `FoldingLine`，按原预算、折叠比例、模型预留、工具预留算限额。保留 JVM 有符号回绕诊断，非正限额不强制改为正数。估算不代表服务计量或硬上限。
- A205–216 对当前窗口使用 R34 只读巨型用户行算法。`changed_rows` 是变化行数，`shortened_rows` 是正文缩短的行数，`omitted_image_rows` 是投影中省略图片的**行数**而非图片数。两种变化可以重叠。只用合成空字符串作为图片引用，不读取图片、不执行编解码，不输出正文或媒体。止于 A217，不进入 A219。没有真实压缩、存储、工具、模型、外部服务、APK 或桥接调用。

### 离线核验

```sh
cargo test --locked --offline --test retained
cargo test --locked --offline --test fold_preview --test window
node tools/retained-budget-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/retained-budget.tsv -
```

[固定 JVM 对照](tools/retained-budget-fixture.mjs)编译 A136、139、152–154、159–174、193–199、200–217、250–253 与 `ContextWindowPolicy.kt:661–700、866–877` 等原纯函数。A178–192 仅代入合成快照。返回召回映射刻意与初始不同，以区分 A139 的旧值和错误的重算；A207–215 的纯算式另用于记录限额。统计正文变化时先排除图片省略通知，避免将仅省略图片误判为正文缩短。[表中](tests/fixtures/retained-budget.tsv)只保存配置、合成行索引、摘要长度、数值和分支。

9 套配置 × 5 份初始历史 × 7 种候选返回窗口 × 3 个候选摘要长度 = 945 组。420 组实际进入返回分支，525 组未进入（其中 105 组关闭压缩），未进入时不假装读过候选内容。199 组有用户行变化，182 组有正文缩短，130 组有图片省略，107 组在同一行上同时出现两者。[7 项测试](tests/retained.rs)另覆盖摘要缺层、错误优先、显式空层、窗口不变、旧结果投影先后次序及预留回绕。未运行设备或实际图片测试。

## R50 · A219 无媒体时不再转换

[`session::no_media::preview_no_media(input, layers, returned)`](src/session/no_media.rs) 先运行 R49，保留前序错误与取消。成功时只证明 **A219 对进入该行的无媒体窗口不增加变化**。例如，A205 已经缩短用户行时，A219 不会还原该行。`NoMediaPreview::retained()` 只提供原 R49 诊断，既不返回消息或媒体引用，也不表示请求已满足字节预算、可发送或已获授权。

- 固定 `ImagePayloadCompressor.kt` Git blob `6c331fcc77bf516b3b4f08b364b1ce0d194064b0`。第 21–31 行的 `downscaleHarness` 只处理带图片列表的用户行。非用户行与 `imageUrls.isEmpty()` 的用户行在第 24 行原样跳过。若每行均跳过，`changed` 保持 `false`，第 30 行返回原列表对象。A219 位于 A200 开关之外，关闭压缩也不会跳过该步骤。
- **新增的 Rust 限制，不是原实现的拒绝规则。** 初始或已观察的返回列表只要有 `UserMessage.image_urls` 非空、`ToolResult.image_attachments` 非空或 `ToolResult.image_data_url` 为 `Some`，就停止并且只报告 `MediaNotHandled`。列表中的空引用、`Some("")`、关闭视觉、先前省略图片或已经换窗都不构成无媒体证明。原实现的工具结果行在第 24 行跳过，不进入 `downscaleDataUrl`。这里按三个结构化字段的存在性判断，不把普通正文当媒体路径，也不保证正文不含引用。
- 不对媒体的缩放、解码成功与否、大小、格式或原样回退作推断。没有编解码、打开附件、读取实际会话、连接存储或调用模型、工具、Android、APK、桥接或网络服务。止于 A219，不运行 A220 或 A244。

### 离线核验

```sh
cargo test --locked --offline --test no_media --test retained
node tools/no-media-identity-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/no-media-identity.tsv -
node tools/retained-budget-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/retained-budget.tsv -
```

[固定 JVM 对照](tools/no-media-identity-fixture.mjs)使用原 A219 语句和上述第 21–31 行。`downscaleDataUrl` 替换为一旦调用就报错的哨兵，不编译 Android 图像实现。对七类合成消息各取一个无媒体实例，穷举长度 0–3 的有序组合（允许重复），共 1 + 7 + 49 + 343 = 400 份列表。每次用新建的列表，逐项核对列表引用相同、长度相同和 1,134 个位置的行引用相同，失败即中止；[结果表](tests/fixtures/no-media-identity.tsv)只保存类型顺序及各长度的通过数、位置数。

[6 项 Rust 测试](tests/no_media.rs)将相同组合逐份作为明确的返回窗口，比较 R49、R50 的诊断和输入不变性，不声称 Rust 返回 JVM 对象。另核对初始窗口、已缩短正文、关闭压缩、先前省略图片、错误与取消优先，以及 7 种非空媒体字段组合 × 初始或返回 × 视觉开关共 28 种停止情况。媒体字段仅为空占位，未作为真实图像测试。R49 的 945 组预算夹具单独重跑，不算作新的 A219 用例。

## R51 · A220 无媒体窗口的字节预算

[`session::payload::preview_payload(input, layers, returned)`](src/session/payload.rs) 只接受与 R50 一样的可核对快照；先前缺层、读取失败或取消等停止原因按 R43–R50 原规则返回。含结构化媒体时仍为 `MediaNotHandled`。没有绕过检查单独注入原始窗口或限额的入口。**只估算 A220 的 Harness 层，不是完整请求的大小，不是硬保证。** 不进入 A221、API 消息投影或发送，不访问历史、附件、工具、真实存储或模型。

- `retained_parts` → `no_media_parts` 在会话模块内部传递同一次计算的 R31 旧结果替换和 R34 用户行替换。关闭压缩时只用 `UserProjection::unchanged` 包装 R48 的未变窗口；构造器从父模块可见改为 crate 内可见，不向调用方公开。旧 R49、R50 的公开入口与返回值不变。不会从行数重造投影、将 UTF-16 替换正文转成有损字符串或把原始历史重算为 A220 的输入。
- A250–253 只读所选窗口内未被覆盖的工具调用行，用调用 ID、原名（缺失才映射）和参数建立详情；同 ID 最后一条胜出。A220 不读折叠前缀的同名详情。R36 的 `enforce_projected_v0460` 使用 R35 的原默认值 4 × 1,024 × 1,024 = 4,194,304 字节。关闭 token 压缩时仍运行。空窗口按原第 714 行提前返回，无前后估值，不能假定为已测 0。
- `initial` 是经过前序投影后、A220 采取动作前的估算，`final_size` 是该步后的估算。`changed_rows` 计不同的变化行；`shortening_steps` 计真正缩短的次数，可重复处理同一行。`stalled_at` 是候选未缩短而停滞时的零基行号，没有候选也可能仍超预算。`estimated_overrun()` 在前后估算缺失或任一有符号算术回绕时返回 `None`。这些额外诊断不是原 Kotlin 返回字段；不向外提供替换文本、参数、ID 或调用能力。

### 离线核验

```sh
cargo test --locked --offline --test payload --test no_media --test retained
node tools/session-payload-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/session-payload.tsv -
node tools/context-inventory.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/context-inventory.tsv -
```

[固定 JVM 对照](tools/session-payload-fixture.mjs)使用原 A136、139、152–154、159–174、193–217、219–220、250–253 与 `ContextWindowPolicy.kt:707–751、798–817、832–864` 等原算式。A178–192 仅代入已知合成快照。A219 的图片处理入口仍是触达即失败的哨兵。A220 直接用原调用的默认参数。仅在测试额外计算未投影的对照值，不将该值传入预算算法。[结果表](tests/fixtures/session-payload.tsv)只记合成标签、模式、行代码、摘要长度、保留起点、行数、前序两种替换行数、原始及前后估值和 A220 改动行数。

- 17 组中 8 组有观察返回、2 组使用初始窗口、7 组关闭 token 压缩。`protected` 的未投影估值为 4,206,256，而同时保留两种覆盖后为 4,191,945，不再触发额外缩短。`active` 同样有两种覆盖，A220 前仍有 4,196,445，缩短后估算 9,885。交换同 ID 的两条工具调用顺序后，最终估算分别为 7,952 与 7,953。均为本地估值。
- 覆盖默认阈值前一字节、相等、后一字节，空列表、UTF-16 代理项切分、转义、返回摘要改变、无候选及候选停滞。5 组发生 A220 行变化，4 组最终仍超估算限额，两类可重叠。[6 项 Rust 测试](tests/payload.rs)另核验迭代次数与行数不同、缺层和取消、有媒体停止、先前诊断保持、临时输入释放、回绕与缺估值不作判断。R42 清单和 R49、R50 夹具独立重生比对，未启动 Android 或真实调用。

## R56 · 默认消息流与工具回执状态（只读）

基线仍是 `v0.46.0`。这是 **从同一份已知消息快照到展示计划** 的 Rust 纯函数，不是请求组装的下一步，也不是新的权限入口。`session::chat::project_flat(Observation<Snapshot>)` 返回 `Result<FlatChat, Stop>`。仅返回枚举、布尔值和原始列表的零基下标，没有任意字符串、引用、计时器、按钮回调或执行能力。它不把会话历史转换成 API 消息。没有连接桥、APK、Flutter、Room、模型、工具或设备。

以下 `C` 指 `feature/chat/src/main/java/top/wkbin/tianxuan/ui/chat/`，`H` 指 `harness/src/main/java/top/wkbin/tianxuan/harness/`。源代码和测试在[离线对照脚本](tools/chat-fixture.mjs)中按 13 个 Git blob 固定。

### 输入与归属

| 原字段 / 来源 | 保留 | 未覆盖 |
| --- | --- | --- |
| `C/ChatViewModel.kt:204–205`、`C/ChatScreen.kt:139–140` 的 `messages`、`running` | 已观察的不可变消息切片和运行标记，保持列表顺序，重复行不去重。 | 不订阅 HarnessLoop，不启动或停掉任何任务。 |
| `ChatViewModel.kt:871–874`、`ChatScreen.kt:181,927–929` 的 `initializing` | 初始化时只返回 `Initializing`，不显示旧的活动标记或列表。 | 不恢复会话、不查询导航状态。旧实现仍计算中间列表；这里仅比较其最终主列表分支，不复现隐藏计算。 |
| `ChatViewModel.kt:348–355`、`ChatScreen.kt:182,927–929` 的 `pendingApprovals` | 只接受本快照已观察的 `toolCallId` 列表，转成 `waiting_call_ids` 集合。等待只是一种显示状态。 | 不接收请求对象。`core/database/.../AgentApprovalEntity.kt:15–41,59–65,112–117` 的 `sessionId`、`status`、`createdAt`、`expiresAt` 是上游筛选、排序和展示到期边界，原仓库在流发射时按 `expiresAt > now` 过滤。本函数不校验这些条件，也不接收 `id`、`toolName`、`argumentsJson`、`workspace`、`riskLevel`、`reason`、`summary`、`resolvedAt`、`operationId`、`argsHash`，不能据此认领或批准。 |
| `ChatViewModel.kt:221–230`、`ChatScreen.kt:158,975` 的 `hiddenSkillSuggestions` | 只接收已观察的 `hidden_suggestion_ids` 列表，按 ID 判断隐藏。 | 不查询技能或设置，不计算、应用或持久化建议。 |
| `ChatScreen.kt:244`、`C/ChatToolLifecycle.kt:13–19` 的 `toolResults` | 从同一切片重建 `toolCallId → (原下标, 结果)`，不另接一张可能过期的表。 | 不用 Compose 的 `remember` 缓存，不以输出长度、行数或末条 ID 代替重新观察。 |

调用方必须保证消息、显示提示和运行状态来自同一会话、分支和版本，下标只能用于该快照。函数无共享缓存，不持有下一帧资源；这并不能验证调用者是否误拼了两个来源。`Observation::Unread / Failed / Cancelled` 分别停止，既不回退为空会话也不重试。这层显式停止是新增保护，不是 Kotlin 的异常处理逻辑。

### 七类输入的 58 处构造字段

源 `H/HarnessMessage.kt:45–195`，沿用 [R22 字段表](tests/fixtures/harness-message.tsv) 的顺序、类型、可空性和默认值。原对象全部借用，不修改、不重新序列化。下表“未读取”只指这次展示计划，不表示从消息 DTO 删除。除表中注明外，连 `id` 和 `createdAt` 都不读。

| 类型 | 参与本步 | 未读取 / 不输出原值 |
| --- | --- | --- |
| SkillSuggestion (10) | `id` 只查隐藏集合。保留行和 `hidden`，不会将隐藏建议当作删除。 | `createdAt`、`action`、`skillName`、`description`、`systemPrompt`、`triggerCommand`、`targetSkillId`、`reason`、`status`。 |
| CapabilityEvent (5) | 仅类型和下标。 | `id`、`createdAt`、`kind`、`name`、`details`。 |
| ModelSwitchEvent (9) | 仅类型和下标。 | `id`、`createdAt`、`fromLabel`、`toLabel`、`fromContextTokens`、`toContextTokens`、`compacted`、`foldedMessageCount`、`compactionPending`。 |
| UserMessage (4) | 类型和下标；倒序扫描的用户轮次边界。 | `id`、`createdAt`、`text`、`imageUrls`。 |
| AssistantText (12) | `totalMs` 只看是否为 null。 | `id`、`createdAt`、`text`、`reasoning`、`modelId`、`providerId`、`promptTokens`、`completionTokens`、`cachedTokens`、`reasoningMs`、`knowledgeSources`。 |
| ToolCall (6) | `id` 用于匹配活动、等待和结果；`tool` 只判断 `SUBAGENT` 卡片类型。 | `createdAt`、`args`、`reasoning`、`rawToolName`。 |
| ToolResult (12) | `toolCallId` 关联，`awaitingApproval`、`success` 和 `metadata["errorCode"]` 选择状态；仅保留该回执的原下标。 | `id`、`createdAt`、`output`、`durationMs`、`approvalRequestId`、`approvalDeferred`、`imageAttachments`、`imageDataUrl` 及其余 metadata。 |

嵌套的 `KnowledgeCitation`（`docId`、`name`、`source`、`chunkIndex`、`excerpt`）和 `ToolImageRef`（`id`、`uri`、`mime`、`width`、`height`、`caption`）仅作为既有 DTO 类型存在。不加载媒体，不查看正文、模型推理、参数、错误详情或真实历史。

### 展示计划和兼容边界

- `C/RoundCollapse.kt:14–40,66–83`、`C/ChatMessageList.kt:126–130,165–182,192–272`：只覆盖默认 `collapseEnabled=false`。原始空列表是 `Empty`；只有回执的非空列表是 `Rows` 且 `items` 为空。`MessageItem.message` 变为角色和 `rawIndex`，`stableKey=message.id` 不跨出函数。`ToolResult` 不生成独立气泡；其下标在工具卡的 `result_index`。`SUBAGENT` 单独标记，其他 30 类不按名称推断。角色不代表激活能力。`expandedOverrides`、`CollapseButtonItem` 的 `roundKey/hiddenSteps/totalSteps/hiddenDurationMs/isExpanded` 及折叠、展开逻辑不在本步。
- `ChatToolLifecycle.kt:31–86`：`prompt` 和 `latest` 分别以 `prompt_index`、`latest_call_index` 表示。只在运行且未初始化时逆序找本轮；遇用户行时记录位置并停，遇 `totalMs` 非空（含 0 或负数）的助手行直接停。已看到的未答复且不等待的调用计入 `active`，第一个为 `latest`。不按时间戳重排。不运行不代表工具失败。
- `active/waiting/results` 是临时表，按调用 ID 精确匹配，不按对象地址或最近距离。结果按列表最后一项胜出，哪怕该项时间更早，甚至位于调用前。不同轮重复同一个 ID 时，旧逻辑也会共用该 ID 的活动和回执状态；保留此显示行为，不将它当作操作所有权。新一轮不会仅因运行标记复活不同 ID 的历史调用，迟到结果仍能更新旧卡。等长替换在同一 ID、同一时间戳下也重算。
- `ToolPhase` 的优先顺序：有 `awaitingApproval` 的回执先显示 `Waiting`，再判成功 `Success`；其余有回执的按 `H/effects/ToolRecoveryNotice.kt:9–34` 和旧界面约定，`TOOL_INTERRUPTED → Interrupted`、`TOOL_OUTCOME_UNKNOWN → Unknown`，其余 `Failure`。只有没有回执时才按等待集合、活动集合、无结果分别显示 `Waiting / Running / NoResult`。`approvalDeferred` 不等于待审批。`NoResult` 不等于 `Unknown`，也不表示可以重试。`label` 的 Android 资源、图标、颜色、计时、通知、复制、文件、重试、审批卡、事件时间线、流式调度均未实现。

### 离线复验

```sh
cargo test --locked --offline --test chat
node tools/chat-fixture.mjs "$TIANXUAN_V0460" "$GRADLE_9_5_0_LIB" | diff -u tests/fixtures/chat.tsv -
```

- [固定 JVM 差分](tools/chat-fixture.mjs) 用 `kotlin-offline.mjs` 的 8 个锁定 jar，编译上述消息记录、`ChatToolLifecycle.kt:15–86`、`RoundCollapse.kt:14–40,66–83`、`ChatScreen.kt:244,927–929` 和 `ChatMessageList.kt:127–130`。跨包 DTO 仅缩短限定名；`remember` 直接计算、资源编号为本地占位，关键信息来自原函数。初始化、空态、隐藏和子代理卡片的条件逐行核对后由纯代码记录结果。折叠入口为不可达哨兵。运行原 `ChatToolLifecycleTest` 6 个和 `RoundCollapseTest` 前 5 个默认分支测试体，使用本地断言，不冒充 JUnit、Compose 或 Robolectric 测试。`ChatToolLifecycleUiTest` 的 4 个原界面用例只核对源码，不宣称运行通过。
- [结果表](tests/fixtures/chat.tsv) 前 960 行每行依次是 `case`、样本码、回执掩码、等待码、隐藏标记和 4 个状态列（停止、运行、初始化且停止、初始化且运行），共 3,840 个明确对照。32 个指定序列另加 48 种回执组合（成功、等待、延后各两值 × 缺失、中断、未知、失效、大小写错误、空串 6 种错误码），分别交叉 6 种等待列表和 2 种隐藏标记。`L/E` 表示初始化/空态；其他形式为“用户下标/最新调用下标 | 行列表”，`-` 表示无下标；每行带原下标和角色，普通卡 `T`、子代理卡 `B` 另带结果下标和阶段。
- 另对 `UTFABKPMSEWIQR` 14 个符号、长度 0–3 的全部有序序列（包括重复）按固定顺序计算相同四列。各长度为 48、672、9,408、131,712 个组合，合计 141,840 个，按长度比较 SHA-256 摘要。这组和明细有重叠，不相加当作不同用例，也不代表任意长度或所有应用状态已覆盖。[Rust 测试](tests/chat.rs)另核对 31 个工具枚举的卡片归类、相等长度的回执替换、重复 ID、原始索引和失败关闭。没有任何真实数据或工具调用。
