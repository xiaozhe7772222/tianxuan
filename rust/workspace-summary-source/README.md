# 工作区登记摘要：来源端的两列游标合同

**只在 Rust 内存里重放合成观察。** 没有数据库、Android 服务、读写接口、FFI、设备调用、按钮或 APK 变更。没有申请权限，也没有把模拟的 `Decision` 当作真实同意的证据。这里核对的是“来源端已获得有效的一次性统计同意时，怎样只得出三项计数”。它不能证明某个库、游标或调用方可信。

## 逐字段基线

原版为 `v0.46.0`，提交 `4fd6a503b33ec1888824957bfdbbd71735716024`。以下是本次核过的原始 Git blob：

| 旧版事实 | 依据与 Git blob |
|---|---|
| `workspaces` 的四列，两个读方法都是 `SELECT * FROM workspaces ORDER BY createdAt ASC` | [WorkspaceEntity.kt 12–36](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/src/main/java/top/wkbin/tianxuan/core/database/WorkspaceEntity.kt#L12-L36) · `4767fe96a6a1f4f50f027061cef482a6e6b1e8a7` |
| Room 版本 57 | [AppDatabase.kt 14–68](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/src/main/java/top/wkbin/tianxuan/core/database/AppDatabase.kt#L14-L68) · `e7250d9e99258b072ac5be04a59aaa50ab3a9e28` |
| 四列均非空，`name` 是唯一主键列 | [57.json 543–576](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/schemas/top.wkbin.tianxuan.core.database.AppDatabase/57.json#L543-L576) · `843630a285625d9e5725470279211763111024dc` |
| 旧 Repository 同时转发读、写、删，不是统计专用接口 | [PersistenceRepositories.kt 215–220](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/src/main/java/top/wkbin/tianxuan/core/database/PersistenceRepositories.kt#L215-L220) · `fdad250f3443d59d46b2cb8b7580da1f9f0bc5a1` |
| 项目列表会检查目录、发现项目，且可能建目录和写登记；观察列表也依赖文件状态 | [WorkspaceManager.kt 150–190](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L150-L190) · `baf1abe5b45cf128c7129cf8973d58c9835b7173` |

| 旧字段 | 新合同 |
|---|---|
| `name`，TEXT | 不投影，不接收，不哈希，不作为排序补键。 |
| `path`，TEXT | 不投影，不接收，既不解析也不验证目录存在性。 |
| `createdAt`，INTEGER / Long | 只接受原始有符号整数，按原顺序非降；直接比较相等、小于，不做减法、纠偏或重排。 |
| `ownsDirectory`，INTEGER / Boolean | 只接受原始整数 0 或 1。构造器初值 true 不补缺，也不能把非零值、文本或浮点数强转为 1。 |

**新增而非原版已有**：专门两列的投影、严格原始类型、256 行上限、60 秒最长时窗、生命周期和明确关闭要求。合成协议只接受未窄化的版本值 57 及有序列对 `[CreatedAt, OwnsDirectory]`。这不是旧 DAO 返回的整个实体，也不是对原库执行的新查询。

## 一次合成扫描

[Source::scan](src/lib.rs) 只借用完整合成事件序列。扫描中只累计三个计数、前一时间及终止状态。调用结束只保留绑定、已占用轮次、单调时钟和失效标志。调用方仍拥有自己传入的合成序列，没有内存擦除承诺。

1. 受信模拟宿主独立给出会话、时钟、用途、一次确认和游标观察。先核对新绑定的首轮 1，之后严格递增到 65,535，不回绕。同一实例内，正确寻址的轮次在验证决定前即占用；拒绝、中止和成功都不能重试该轮。错误绑定或错误起始轮次不能抢走下一轮；同绑定的时钟仍必须单调。撤销或失焦优先于路由检查，永久关闭实例。没有跨实例、进程或重启防重放保证。
2. 只接受本次绑定与轮次的 `SyntheticCounts`。确认不早于先前观测，且 `0 ≤ confirmed_ms ≤ start.now_ms < expires_ms`，从确认到截止最多 60,000 毫秒。每一步都重新核对绑定、轮次、当前前台状态和时间，截止时刻不含。取消只耗用本轮；同绑定时钟倒退永久失效。单文件许可、任务结果、自检通过或 root 均不构成此次同意。
3. 唯一成功序列是 **0–256 个 Row → Exhausted → Closed → 序列结束**。`Exhausted` 表示明确确认正常读完，`Closed` 表示资源已成功关闭、快照已成功结束。二者不可相互代替。任何时刻出错记为 `Failed`，缺事件、提前关闭、重复终止和尾随事件都整批拒绝。第 256 行后若仍有下一位置，只需发 `HasMore`，不取那一行的列；误送完整第 257 行同样拒绝。不允许用“最多返回 256 行”的截断结果伪造 EOF。
4. 只有最后一次检查通过才能返回 `Counts { rows, marked_owned, adjacent_ties }`。三项是登记行数、历史标记为 1 的行数、相邻时间相等的对数。连续三个相同时间贡献 2 对，不表示项目冲突。只有确认读完且关闭成功的空快照才给 0/0/0。没有默认 3/2/1；[上一检查点的固定样例](../workspace-summary-host/)只做交叉对照，不依赖或调用其宿主、帧和 UI。失败只有内部有限错误类型，无计数、索引、值、原行、名称或路径。

## 真正读库前仍缺什么

- 必须由**源应用**验证端点、当前用户、调用方和明确的一次性统计同意，先验证再读。只有已存在、只读、兼容、单一一致快照可用。核实实际版本、结构、类型、列来源和投影；schema 57 的 identityHash `9a9e264c167571d95c7ff8deef0f6041` 只是兼容性线索。缺少可信来源时不可用，不能猜路径、开任意库、自动升级、调用旧列表或回退到样例。
- 本库验证**模拟轨迹**，不能在读取前拦截真实 I/O，也不能证明调用方没有漏报事件。日后适配器必须在源端逐步取值，不跨进程传递或缓存原始事件数组。读取前、每次推进和发布前重新验证有效性；撤销、换绑、失焦立即停止和失效。任何失败都必须独立关闭游标、结束快照、丢弃结果并处理清理失败；不能依赖一个已中止的重放继续接收撤销事件。
- 对外只应传有限状态与成功时的三项计数，并单独校验来源、用途、协议版本、轮次和展示时效。失败不附任何计数或内部原因，不能记录原行。展示前需独立核实用户仍在前台并且同意未撤回。这里没有这条传输链路。登记数不是 IDE 中可打开的项目数，标记不是文件所有权。同意只覆盖当次统计，不授权枚举、打开、复制、写入、注册、删除、挂载或执行。

## 离线复验

独立 `no_std` crate，无外部依赖。Rust 1.85.1，在此目录执行：

```sh
cargo fmt --all -- --check
cargo test --locked --offline
cargo test --locked --offline --release
cargo clippy --locked --offline --all-targets -- -D warnings
cargo clippy --locked --offline --target aarch64-linux-android --lib -- -D warnings
cargo build --locked --offline --target aarch64-linux-android --release --lib
```

[游标测试](tests/cursor.rs)独立排序和去重对照 299,593 组有限输入；其中 7,937 组非降。另枚举长度 ≤6 的 19,531 条终止序列，以及 33,153 组长度与边界计数，覆盖每个长度的全部单项取值，不声称穷举三项笛卡尔积。覆盖 65,536 个短版本值及高位别名、121 种列布局、每个位置的类型错误和全部未完成前缀。[授权测试](tests/authority.rs)覆盖 1,554 个生命周期变体、各位置时钟倒退、撤销优先、65535 轮耗尽与隔离。两项编译失败测试阻止直接克隆状态和默认调试打印观察。ARM64 只交叉编译 Rust 库，不是 Android 运行、动态库链接或 APK 验收。
