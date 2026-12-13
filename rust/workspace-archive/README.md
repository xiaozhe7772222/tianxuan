# TianXuan 工作区归档兼容层

本 crate 处理原版 [项目标记、ZIP 成员预检与字节流校验](evidence/README.md)，并串接归档导入与回滚的纯内存状态，支持从目录快照推导重建索引的候选项。它不是完整 ZIP 导入器。无外部依赖、无文件读写和网络调用。原始归档标记绝不等于受信任项目身份。

## 接口

- `samples::workspace_sample_v1(u32) -> i32` 实跑[五个固定内存样例](evidence/SAMPLES.md)，仅返回有限数值。没有公开路径或行参数，不是 C 导出或 APK 接入。
- `replay::replay_list` 串接[历史 listProjects 157–171 行的合成输入](evidence/REPLAY.md)。只有第二次读取成功且逐序四列完全匹配，才接受显示观察；拒绝失败后的伪结果。不提供写计划或权限。文末给出仅限内置样例的 APK 接口建议，未接入应用。
- `receipts::review_receipts` 仅检查[合成复查、逐条操作及第二次读取的历史回执](evidence/RECEIPTS.md)。区分未到达、空、异常和已返回前缀；不能据此推定整批回滚、持久化、授权或可重试。没有写计划。
- `first_read::review_discovery` 从[首次合成登记与独立规范观察推导候选](evidence/FIRST_READ.md)。保留失效路径的原名称和重复诊断；只比较候选，不复查或登记，不推导第二次读取结果。
- `list::list_after_read` 组合[一次性列表第二次读取后的过滤、稳定排序、七字段转换](evidence/LIST.md)。保留原行号、实际访问顺序和逐行失败；不推测或执行前置重登记，不把过滤视为删除。
- `order::sorted_rows` 只复现 [listProjects 的稳定排序](evidence/ORDER.md)。接收已完成祖先过滤的投影，按离线 JRE 21 小写键的 UTF-16 顺序返回原行号。大写 Σ 需要明确的分词观察，不猜测；不登记、不改名，不用于观察流。
- `observe::observe_batch` 复现 [observeProjects 单批投影](evidence/OBSERVE.md)。保留原顺序与同路径多行，分清过滤、返回空、逐行异常和整批失败；不做发现、登记、排序或异步订阅。
- `project::project_from_entity` 合成[单条工程的七个显示字段](evidence/PROJECT.md)。旧版返回空、查询异常和可显示记录分开；标记、估算及溢出诊断跟随结果，显示不表示可操作。
- `size::size_of` 对[有序合成树](evidence/SIZE.md)复现工作区显示大小。保留链接排除、不可列目录、异常和有符号溢出；不是实际占用、归档限额或访问许可。
- `guest_display` 分开复现[旧版 guest 显示路径与共享存储提示](evidence/GUEST_DISPLAY.md)。只消费虚拟规范键和查询结果；路径不是登记、访问、可共享或需要挂载的证明。回退字符串只供复核，不生成 guest 标签。
- `package_label::extract_package_name` 只从[有界的合成文本抽取旧版显示标签](evidence/PACKAGE_LABEL.md)。首个匹配可能来自注释或被截断，不是可信应用身份、脚本参数或授权凭据。
- `detection::detect_project_type` 只从[合成观察值推导旧版显示类型](evidence/DETECTION.md)。精确标记优先于结构；保留首次匹配原因、列表顺序和查询异常。不验证目录可用性、权限或项目身份。
- `reconciliation::review_existing` 比较[已有私有目录的登记冲突](evidence/RECONCILIATION.md)。区分普通重关联和本地归档导入的首个历史阻断点，保留完整的冲突分类。既不自动批准，也不返回写入或删除动作。
- `projection::project_registered` 只对已经登记的条目做[整段祖先过滤](evidence/PROJECTION.md)，返回原行序号与可见性原因。两次规范路径查询分别建模。过滤不删除记录，保留不表示有访问权。
- `discovery::discover` 仅处理[虚拟目录快照](evidence/DISCOVERY.md)，按旧版顺序返回候选名称与目录标识。候选一律不拥有目录，不代表用户授权、已登记、可读写或可删除。
- `progress::Timeline` 单独复现[进度节流与取消时序](evidence/PROGRESS.md)。只消费事件和合成的带符号纳秒值。回调既不是校验凭据，也不是提交成功信号。
- `pipeline::begin` 是本地导入流程的组合入口。接收宿主已核实空目标的事务记录，依次核对输入关闭、预检、各文件实际长度与 CRC、归档关闭和目标复核。只有全部通过后才提供只读提升布局；必须按宿主实际顺序登记直接子项、确认暂存清理，再交回事务记录。见 [内存全流程验证](evidence/PIPELINE.md)。
- `transaction::Import` 和 `ExportPhase` 单独描述成功回执与 [失败清理尝试](evidence/TRANSACTION.md)，不验证字节也不执行清理。不可手工补一条 `TreeValidated` 代替组合流程。
- `entries::preflight` 接收实际压缩字节计数、ZIP 全局注释和中央目录各项的原始名称、声明大小、CRC，校验路径/预算/包装层，按输入顺序返回可提升的相对路径。**不能据此直接写文件**，详见 [预检边界](evidence/LAYOUT.md)。
- `streams::InputCounter` 逐块累计整包已读字节，`streams::Verifier` 逐个校验已解压成员的实际长度、累计长度和 CRC32。全部文件核完后才能取得完整校验计划。详见 [处理顺序和失败条件](evidence/STREAMS.md)。
- `MetadataProbe::from_text` 读取有效 Unicode 文本的前 8,192 个 UTF-16 码元，`from_utf16` 可保留宿主探测产生的非成对代理项。四个字段通过 `field` 返回借用切片，区分未找到、空值和未知枚举；`has_type_marker` 对应发现规则，`recognized_type` 对应精确类型识别。两者均不能单独决定注册。原版实际查询 name、type；另两项仅按同一读取规则提供给迁移核对，不解析或信任旧时间戳。
- `SelectedName::parse` 校验用户选定的标签。它不是路径，不能用于拼接、替换或推断已有工作区目录。参考字符分类来自 JRE 21，详见 [JVM 对照说明](evidence/MARKER.md)。
- `encode_marker` 总是输出 UTF-8 四行和最终 LF，时间以有符号 64 位毫秒传入。ZIP 导入时必须使用用户选择的名称和类型、固定来源 `ImportSource::LocalArchive` 和当前宿主时间，不得直接把存档中的旧值重新写回。另一个 `encode_unlink` 只生成取消关联标记的内容。
- 调用方仍须在安全边界内读取普通文件，限制 I/O、可靠解码并处理失败，核验宿主真实路径、唯一登记和目录归属。标记写回仍需原子替换及独立的持久化失败处理。不得用不可靠的解码替换字符认领旧名称。这里没有 ZIP 解压、文件发现、Room、SAF、RootFS、chroot 挂载、Flutter 或设备集成。

## 复验

在 crate 根目录，使用 Rust 1.85.1、Node 24 和已安装的 Android ARM64 Rust 标准库：

```sh
node --check evidence/verify-samples.mjs
node evidence/verify-samples.mjs /path/to/tianxuan-v0.46.0
cargo fmt --all -- --check
cargo test --locked --offline
cargo test --locked --offline --release
cargo clippy --locked --offline --all-targets -- -D warnings
cargo clippy --locked --offline --target aarch64-linux-android --lib -- -D warnings
cargo check --locked --offline --target aarch64-linux-android --lib
cargo build --locked --offline --target aarch64-linux-android --release --lib
```

ARM64 检查和构建只验证库目标，不是启动 APK 或平板验证。
