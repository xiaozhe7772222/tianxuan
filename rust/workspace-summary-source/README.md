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

## 新增：逐动作核权与清理

[Source::scan_stream](src/stream.rs) 与前一版 `scan` 使用相同的轮次、时间、投影、计数和排序规则。**仍是合成的操作回放**：传入的 `Opening`、`Advance` 和 `Field` 是假想回执，不是句柄，不会执行真正的读取、关闭、回调或申请权限。测试可以截取动作名称；发布库没有事件缓冲区或观察回调。两种入口共享同一实例已占用的轮次，不能换入口重试。

| 动作 | 何时核验与停止 |
|---|---|
| 模拟打开 | 先核目的、绑定、轮次、前台和时限。拒绝时没有任何动作。未获取资源的 `Unavailable` 不接管清理；若打开方曾部分获得资源，必须先自行释放，不能谎报未获得。 |
| 已接管 | 从 `Acquired` 起负有一次清理义务，打开后立即失效或投影错误也一样。 |
| 模拟推进 | 每次推进前后都核验，包括确认 EOF 的那一次。第 257 个位置即拒绝，不取任何列。EOF 后发现还有动作直接拒绝，不推进或窥读尾部。 |
| 两次模拟取列 | 两列各自在取值前后核验。第一列读取失败或不是整数，不再取第二列。第一列是整数时，沿用整行检查的优先级：先验两列类型及 0/1，再验有符号时间顺序。任一失败后不再取行。 |
| 模拟清理 | 无论已有结果、失败、过期或撤销，已接管后一律只尝试一次清理。清理不依赖继续读取的许可。只有成功读完、关闭可证且关闭后的当前状态仍有效，才交出计数。清理失败、无回执或清理回执串轮、换绑，会永久关闭该实例；此前已有错误时返回首次错误，但仍处理清理失效。 |

[动作测试](src/stream_tests.rs)逐个核对 256 行的推进与两列访问前后、EOF 前后、打开后和清理后，共 1,540 处，分别注入 7 种失效，形成 10,780 个**准确动作前缀**检查。同时验证打开前拒绝、第一列失败、已获资源的退场、未经证实的关闭、跨入口重放和新一轮无残留。

### 如何复核两种“等价”

[差分测试](tests/stream_parity.rs)正常运行时比较重构后的原入口与逐动作入口。还可把基线单独编译为旧版库，避免只在重构后的同源实现之间自比。基线为 [c23efee 的独立 lib.rs](https://github.com/xiaozhe7772222/tianxuan/blob/c23efee3d20e25f271555f7bb925f2d43f323de2/rust/workspace-summary-source/src/lib.rs)，Git blob `cd9da1ea0454ac71590c63955821f0d3bc1c22c1`。在有该提交的本地仓库里，从本目录执行；临时目录只放公开源码副本和本机测试文件：

```sh
set -eu
tmp=$(mktemp -d)
GIT_NO_LAZY_FETCH=1 git show c23efee3d20e25f271555f7bb925f2d43f323de2:rust/workspace-summary-source/src/lib.rs > "$tmp/prior.rs"
test "$(git hash-object "$tmp/prior.rs")" = cd9da1ea0454ac71590c63955821f0d3bc1c22c1
rustc --edition=2021 --crate-name frozen37 --crate-type rlib -D warnings "$tmp/prior.rs" -o "$tmp/libfrozen37.rlib"
rustc --edition=2021 --crate-name tianxuan_workspace_summary_source --crate-type rlib -D warnings src/lib.rs -o "$tmp/libcurrent.rlib"
sed 's/^use tianxuan_workspace_summary_source as baseline;$/extern crate frozen37 as baseline;/' tests/stream_parity.rs > "$tmp/control.rs"
test "$(grep -c '^extern crate frozen37 as baseline;$' "$tmp/control.rs")" = 1
rustc --edition=2021 --test -D warnings "$tmp/control.rs" --extern frozen37="$tmp/libfrozen37.rlib" --extern tianxuan_workspace_summary_source="$tmp/libcurrent.rlib" -o "$tmp/compare"
"$tmp/compare" --test-threads=1
```

- **计数或错误类型相等**：299,593 组合成时间/标记序列和另 4,099 组位置、类型、故障及上限检查，逐项比较结果。
- **是否放行与成功计数相等**：再对 58,593 组短序列和清理组合比较，只有 6 组放行。对不完整或相互矛盾的轨迹，错误类型不保证相等。实际有 7 组 `Sequence → Incomplete`、7 组 `Failed → Incomplete`（未见 EOF 即停，不让后续清理改写首错）和 5,850 组 `Failed → Sequence`（EOF 后有尾部即停，不执行尾部故障）。测试固定这三种差异及各自数量；其余结果须完全相同。没有把这些拒绝算成成功读取。

不把模拟动作序列交给真实来源，不把计数、错误或操作名当作权限。真实适配器必须在来源端验证一次性同意、核实实际数据源并执行有保证的资源回收；本检查点不含这部分，也未增加演示入口。
