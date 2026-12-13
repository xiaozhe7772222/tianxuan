# 天玄数据契约：设置页模型档案

兼容来源：[v0.46.0 / 4fd6a50](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 的 AiModelEntity、AiModelExport、AiProfileBackupCodec、AiProfileWriter、SettingsDataStore。2026-12-13 新增无第三方依赖 Rust 类型映射与纯导入计划，遵循上游 GPLv3。

## 已实现的边界

- StoredModel 对应 harness_models 的全部 26 列；LegacyProfile 对应旧档案 22 字段，LegacyBundle 对应 4 字段。SharedFields 是 Rust 内部的 19 个复用字段，旧存储和 JSON 仍为平铺格式。
- 默认导出不读取密钥池。选中包含密钥也仅在引用非空时调用宿主解析器。传递的是仅本次操作有效的 KeyHandle，**不能**把数字句柄当密钥写入 JSON。包含网址和自定义请求头的对象仍属私有信息，不提供 Debug 输出。
- 宿主在凭据边界内按 apiKeys 后接 apiKey 的顺序调用 with_key_lines；每个非空行按 Kotlin 空白规则去重，宿主必须为相同内容提供相同句柄。不要通过通用日志或可调试的 UI 消息传入原文。重复档案 ID 不按唯一行计数。
- 导入计划按来源顺序保留活动状态、已有创建时间、密钥引用及未替换的密钥池。没有原活动档案时，最后激活第一条有效记录。作用域是设置页批量导入，不是只预填第一条的首次引导页。
- 旧格式**不是整库备份**，不含 secretRef、isActive、createdAt、apiKeyCount 和两项压缩预算。相同 ID 导入可能清空原压缩预算。额外警告标识覆盖预算、目标变化时保留旧凭据、引用冲突和无效写入引用，不改变旧版投影。必须先复核整批计划，不能部分执行后才发现冲突。宿主不能把密钥库不可用当作空池。

## 尚未接入

这不是原始 JSON 解析器，也没有将数据写入 Room / DataStore、调用 Keystore、JNI、网络、APK 或设备。传入对象前由独立的兼容解码层处理宽松 JSON、未知字段、类型强制和默认值。object_profiles 只选择已解码的非空包或回退单档案；数组直接传给 plan_import。实际跨存储提交、中断恢复、用户授权与密钥生命周期仍需独立验证。Rust 交叉编译结果是库，不是可安装 APK。

```sh
cargo fmt --all -- --check
cargo test --locked --offline
cargo clippy --locked --offline --all-targets -- -D warnings
cargo check --locked --offline --target aarch64-linux-android --lib
cargo build --locked --offline --target aarch64-linux-android --lib --release
```
