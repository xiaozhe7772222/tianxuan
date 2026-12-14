# 旧设置：保存的首选与有效模式

解析调用方已经读到的一对可选字符串，另对已打开的设置对话框提供纯事件模型。结果用于解释旧设置快照，**不是本机运行状态或权限**。
不读写 DataStore，不恢复、切换或选择后端。未映射选项长说明、运行时原因及授权状态。

## v0.46.0 对照

固定提交 `4fd6a503b33ec1888824957bfdbbd71735716024`。

| 来源 | 本次规则 |
| --- | --- |
| core/model/…/ExecutionMode.kt:14–16,26–28,39–41,54–57 | 三个 ID 与短标签；按 JVM 单字符忽略大小写，不去空白。退役 ADB 或其他未知值均为 PRoot。 |
| core/datastore/…/SettingsDataStore.kt:202–203,318–333、PreferenceFacades.kt:35–43 | `execution_mode` 缺失时按 PROOT 解码。仅当 `preferred_execution_mode` **缺键**时才继承旧键；空串或未知值不继承。存储层 `executionMode` 是有效值别名。 |
| feature/settings/…/SettingsViewModel.kt:613–618、LinuxEnvironmentSettingsScreen.kt:60–62,74–80,207–220,264–269 | 视图模型同名字段却指首选。对话框选中 `preferred`；列表用 `recorded_effective` 的短标签。只要两值不同就加“（已降级）”，不作高低排序。 |
| runtime/…/LinuxRuntimeImpl.kt:494–515,689–706 | 非交互路径另读活动状态，交互路径有独立构造逻辑；两者都不能由此快照推定。 |

Rust 对照 `db0ebe4d6c4d32147099cc419bd331ad8f2d8194` 的 runtime-core：35 个 Rust 文件中没有双键解码。
`preview_report::Capability` 是核验项，`read_only_request::Backend` 是请求上下文；
二者都不从 `SavedMode` 转换。本次不改它们、旧夹具或 Cargo 依赖。

## 已打开的模式对话框

同一版本 `LinuxEnvironmentSettingsScreen.kt:74–84,235–236,264–277,283–296`：

- 空闲时，请求退出或点“关闭”只隐藏对话框，不返回选择。
- 点任何模式（包括已高亮的首选）立即关闭并返回该项意图，没有第二次确认或“先选再取消”的草稿。
- 切换中，退出请求被忽略，关闭键和全部选项禁用；对话框保持打开。

`ModeDialogInput::resolve` 不接收可写设置，也不判断切换结果。
`SettingsViewModel.kt:623–635` 中后续异步处理不在本模型内。退出对话框不等于撤销已经提交的选择。

## 离线复验

在 `rust/runtime-core`，Rust 1.85.1：

```bash
cargo test --locked --offline --test saved_modes
cargo check --locked --offline --target aarch64-linux-android --test saved_modes
```

6 项主机测试覆盖 9 对模式、缺失和异常输入、624 种大小写写法及 5 种对话框输入的空闲与切换中两种状态。
独立用 Temurin 21 的 String.equalsIgnoreCase 对 ID 中 10 个不同字母逐一比对全部 UTF-16 单元；
额外匹配 S 的 ſ、I 的 İ/ı、K 的 K。此为宿主 JVM 对照，非 Android 运行结果。
ARM64 仅类型检查，未启动任何后端。
