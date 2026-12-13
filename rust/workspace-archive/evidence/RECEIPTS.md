# 名称复查和第二次读取：仅校验已给回执

`receipts::review_receipts` 对应正式版 [WorkspaceManager.kt 162–167 行](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L162-L167)。输入是合成规范根、[首次发现](FIRST_READ.md)的有序名称/相对键对及完整历史事件。**它不是登记器或写计划**。不读取目录、时间或数据库，不生成实体或路径，不执行、更正、授权或重试操作。

## 先判断哪些调用真的返回了

原版这里有登记互斥锁，**没有包住整批操作的数据库事务或补偿逻辑**。例如先出现 A 的 upsert 返回，再出现 B 的 upsert 抛错：

- 原调用在 B 处中断，后续候选和第二次读取均未到达。A 可能已经写入。B 的最终存储效果仅凭这个异常不能确定；不把它记为成功，也不证明没有写入。
- 即使全部 upsert 已返回，最后的 listAll 仍可能抛错。此时没有列表可展示，不能倒推此前写入都被撤销，不能用首次读取填补。互斥锁不是持久化、隔离其他写入者或整批回滚的证据。
- Rust 保留 Visit 前缀（包含抛错的候选）和 SecondRead 的 NotReached、Threw、Returned 三态。`upserts_returned()` 只统计有正常返回回执的调用，绝不是持久化行数。没有内存数据库模拟写入，也不从前缀推断第二次读取。
- 只有第二次读取正常返回，原版才把它的实际行交给[后续过滤、排序和显示](LIST.md)。即使没有候选，也要区分空列表、异常和缺少回执。返回行按原顺序原样借用，不以名称、目录、首次登记或先前回执修补或去重。

## 原始字段和检查边界

基线 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)，[源码锁](contract.json)。本步独立复制并逐项核对前序提交 `c1b5575feb241a26e550c6340300c64b9900f431` 中的 96 份 crate 文件。

- WorkspaceProjectIndex.kt，Git blob `c2ad8059325b70531e9c348dc9ef7f6d697e2cc9`，86–95、123–124 行。按 linkedMap 的插入顺序使用名称和目录。不按名称重排，不拿别名替代目录。Pair 只借用两项，不声明来源可信。
- WorkspaceManager.kt，`baf1abe5b45cf128c7129cf8973d58c9835b7173`，146、154–171 行。每个名称都有独立的 findByName。非空直接跳到下一个，不看返回实体的路径、时间或拥有权。仅空值才会使用目录路径和 lastModified，并将四列传给 upsert。逐项查询、取时间、upsert 以及第二次读取都不在后续逐行 runCatching 中。任何一步抛错都立即停止。
- WorkspaceEntity.kt，`4767fe96a6a1f4f50f027061cef482a6e6b1e8a7`，12–19、26–33 行。name 是精确匹配的主键；path 是原 dir.path，按原规范根和完整段边界比较，不修剪、折叠大小写、替换反斜杠或规范化。createdAt 必须等于该次 lastModified 的有符号 Long 毫秒，零也原样使用，不能用当前时间或标记时间替代。ownsDirectory 明确为 false，不能采用实体默认 true 或继承历史记录。DAO 用 REPLACE 而非仅在不存在时插入；复查不等于有权覆盖。listAll 按 createdAt 升序，等值时无其他排序保证。
- PersistenceRepositories.kt，`fdad250f3443d59d46b2cb8b7580da1f9f0bc5a1`，35–41、215–220 行。RoomWorkspaceRepository 逐次委托 DAO，没有在这里引入整批事务。
- **合成输入约束不是原版新增异常。** 校验根、候选结构、精确查询名以及查到的实体名称；拒绝重名、重键、候选父子冲突、可疑段、缺失/额外/乱序事件、取时间的对象不符和四列任一不符。Invalid 不伪装成历史异常。对象仅是观察值；不重新做发现或校验真实目录、时间、权限、存储一致性、并发和取消时机。通过检查不证明候选确实存在或获得使用权。

## 离线重放

临时 JVM 对照把原文 162–167 行置于 run 内，沿用原四列实体（去掉 Room 注解），以纯内存 File 和 workspaceDao 替身按给定状态回报并记录调用。字节码确认 findByName → getPath → lastModified → upsert → listAll 的调用点，不含实际 File、Files、Room、SQL 操作。替身不更新输入行。离线 JRE 21 与 Kotlin 编译器/标准库 **2.3.20**；项目声明 **2.4.21**。不是声明版本或 Android 执行结果，构建本库不依赖 Kotlin。

[receipts.tsv](receipts.tsv) 的 LF 版 SHA-256 为 `bdf312f5fb80305c59db80b97ba22416d200430381fe39c0b2567a15c55f689c`。八列分别为 [first-read.tsv](first-read.tsv) 数据行号（从 1 起，不含表头）、逐候选状态、独立重读状态、实际合成历史、正常完成前缀、终态、重读返回行、是否到达重读。只适用于本组合成夹具的编码，不是数据交换或写入格式。

- H 表示已查到同名行（外部合成路径，交替拥有权），其余正常查询返回空。Q、M、U 分别在查询、取时间、upsert 时抛错；U 的时间为 −17。Z、N、P、S 分别为 0、Long.MIN_VALUE、Long.MAX_VALUE、1700000000123，且合成 upsert 正常返回。重读 E 为空，A/B 是三条独立记录，含两种同时间戳次序，T 为抛错。
- 轨迹 F、M、U、R 依次表示查询、取时间、传入实体和重读；短横表示空，叹号表示抛错，加号表示返回。四列实体以冒号分隔。正常完成前缀只记录 H 或 U，不含失败候选；Rust 另保留失败位置和阶段。
- 遍历首次读取成功的全部 1,431 批；第 77 批覆盖三个候选各八种状态与四种重读状态的全部组合，第 9 批覆盖无候选，第 95、96 批各覆盖六个候选的三组混合及每处三种中断。相同输入去重后 3,649 批、20,136 条事件。7,021 次查询：596 次查到、5,861 次未查到、564 次抛错。取时间和 upsert 各抛错 564 次；5,297 个合成 upsert 中 4,733 个正常返回。1,692 批没到重读，1,957 批到达重读，其中 132 批抛错、132 批空、1,693 批返回非空。
- 在此前至少有一次 upsert 正常返回的合成历史中，后续查询、取时间和 upsert 抛错各 264 批，重读抛错 128 批。合计 920 条**可能部分成功的故障路径**，不是 920 次实际数据库写入。
- Node 用 BigInt 独立重建整套轨迹。Rust 另逐项拒绝全部 20,136 个截断前缀、16,487 处相邻交换、3,649 次额外重读、21,188 次单列变异，另测发现候选接入、别名、根边界、尾空格及错误分类。

```sh
node --check evidence/verify-receipts.mjs
node evidence/verify-receipts.mjs /path/to/tianxuan-v0.46.0
cargo test --locked --offline --test receipts
cargo test --locked --offline --release --test receipts
```

完整回归、Clippy 与 Android ARM64 库目标核验见 [crate 说明](../README.md)。仅编译出 Rust 库不等于已进入 APK。核对预览 0.1.6+7（源码 `a99442fafe6ebd22ba3c7df84490cd64cc01891f`）的 tablet_app/lib/main.dart、fixture_workspace.dart 和 rust/android-bridge/Cargo.lock：预览使用隔离示例目录和任务状态桥，不依赖本库。这里不接入旧目录、实际登记、设备或安装升级。
