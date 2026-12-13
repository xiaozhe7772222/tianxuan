# 单次合成快照：宿主侧计数合同

**独立 Rust 库，不接预览 UI，不增加 C/JNI 导出。** 不获取 Android 权限，不打开 Room、目录、用户文件或网络，不接受文件名、路径、句柄、账户、指针、授权位、外部帧或任意样例编号。本步不建议往 APK 再放一个自检按钮。

## 为什么单独核验

[现有五项自检](https://github.com/xiaozhe7772222/tianxuan/blob/8cc18b18938613f172ccf09d873afaf3b377ae5f/tablet_app/lib/workspace_selftest.dart)验证旧版列表和失败回放：每个固定 ID 只接受对应的 101–105。它回答的是“此次模拟是否符合预期”。本库只回答“给定一条明确的合成快照查看动作，可否在展示时一次性取出三项聚合值”。没有复用任务状态、五个回放码、文件计数或单文件许可。两者不会相互触发。

唯一内置来源是 [TXWI v1 的 signed-tie](../workspace-ingress/evidence/frames.tsv)，不是原版导出文件。三个临时序号和两列合成值分别为 `(3, i64::MIN, 1)`、`(1, 7, 0)`、`(2, 7, 1)`。独立参考字节仅替换受信宿主已经占用的绑定和轮次；另一路从三条定型常量构造 52 字节帧。先比对两份字节，再由[原有门控](../workspace-ingress/src/preview.rs)解析、核验并排队。除下列三项外，任何结果都不得展示为这份快照：

| 输出 | 唯一符合本夹具的值 | 不能推导 |
|---|---:|---|
| rows | 3 | 不是 IDE 可打开的项目数或磁盘目录数 |
| marked_owned | 2 | 只表示历史标记为 1 的行数，不代表当前所有权、读写或删除权 |
| adjacent_ties | 1 | 按现有顺序相邻时间相等的对数，不是重复项目或冲突数 |

返回的是实际解析值，不在错误时补成 3/2/1。数字不是设备检查结果、凭据或授权凭证。原始样例字节和模拟时间不会返回。

## 仅供合成宿主验证的调用顺序

1. 宿主为每个独立会话分配从未复用的非零绑定，使用 `BuiltinHost::new`。调用串行化，轮次从 1 递增，不回绕。每次都使用同一单调时钟的当前毫秒和当前可见性，不能从旧回调里取旧时刻。绑定和轮次只是路由标签。
2. `offer` 只记录这次询问的绑定与轮次，不能显示内容。未来如果需要验证交互，预先说明“只显示内置合成快照的三项计数，不读取或修改现有项目”。此处没有真实提示界面。
3. 只有对应前台动作的受信宿主处理器才可调用 `on_builtin_click`。无点击就不调用，取消用 `cancel`。函数不是手势认证器；恶意调用方可以模拟事件，但只能触及固定的合成常量。不要把外部输入转换成点击。该方法成功只返回 `Ok(())`。
4. `present` 必须在准备显示时重新观察当前宿主状态；只交付一次。总期限为从 offer 开始的 60,000 毫秒，截止时刻不包含在内，晚点击不能延长。错误轮次或其他绑定的动作不能接手本轮；同轮重复提交清空排队结果。到期、取消或错帧后只能重新占用下一轮。失焦、后台、撤销、宿主替换或销毁时立即调用 `detach`，不得等下一条回调；时钟倒退也永久关闭。宿主必须清掉已呈现的旧结果，Rust 无法撤回已经交出的值。

## 真正的只读能力：下一个独立边界，尚未实现

固定来源 [v0.46.0, 4fd6a50](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)。[WorkspaceEntity.kt 12–36](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/src/main/java/top/wkbin/tianxuan/core/database/WorkspaceEntity.kt#L12-L36) 与 [导出的 schema 57，543–576 行](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/schemas/top.wkbin.tianxuan.core.database.AppDatabase/57.json#L543-L576) 给出以下四列。实际读取前必须先有经验证、由源应用控制的只读服务；当前没有接入这种服务。不允许凭 root、同名包、路径、签名外观、选过某个文件或自检通过来代替用户当次明确选择和可信的端点身份。

| v0.46.0 字段 | 源应用持有的信息 | 仅本次统计可使用的最小内容 |
|---|---|---|
| name | 非空 TEXT 主键 | 不投影、不传出、不做哈希。合成序号不代表真实主键。 |
| path | 非空 TEXT | 不投影，不解析实际目录、别名、挂载、共享位置或 URI。 |
| createdAt | 非空 INTEGER，Kotlin Long | 在来源端按有符号值升序，仅比较相邻相等，不做减法或时钟有效性推断。没有次排序键，不用名称打破平局。 |
| ownsDirectory | 非空 INTEGER，Kotlin Boolean 初值 true | 仅在来源端接受真实整数 0 或 1，求 1 的数量。不能用构造器默认值补缺、把非零强转成 true 或把原应用的标记转成新应用权限。 |

**来源与副作用。** [AppDatabase.kt 14–68](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/src/main/java/top/wkbin/tianxuan/core/database/AppDatabase.kt#L14-L68) 的版本为 57；导出 identityHash 是 `9a9e264c167571d95c7ff8deef0f6041`。版本、结构和 identityHash 只用于兼容性核验，不是身份认证。原表查询为 SELECT *，[Repository 215–220](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/src/main/java/top/wkbin/tianxuan/core/database/PersistenceRepositories.kt#L215-L220) 还提供写方法；不要把 DAO 或整个数据库交给预览。尤其不能调用 [WorkspaceManager.kt 150–190](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L150-L190)：观察路径会检查文件，列表路径会建目录、发现并可能写登记。原始行的数量和过滤后的项目数量不是同一口径。

**建议的下一个验收顺序，不是本库的能力：**

1. **先同意，再读。** 由源应用明确告知“本次统计工作区登记的三项计数，不读取项目内容”，核实本次用户、接收端、前台、作用域、绑定、轮次和到期时间。取消、缺失、来源异常或身份无法核实则不读取。不要打开任意数据库、猜测共享位置、触发自动建库、自动升级或恢复。若现有隔离预览没有这样的来源，直接标记不可用。
2. **来源端就地聚合。** 仅在已有且兼容的只读数据源、单一一致性快照中取 createdAt 和 ownsDirectory 两列。建议上限 256 行，多读第 257 行仅作溢出判断；超限、原始类型错误、字段空缺、乱序、中断、撤销或游标失败则整批拒绝，不截断也不补空。确认读取完整且确为零行时才返回 0/0/0。不得回传行、时间、布尔清单、名称、目录、其他表或数据库副本。
3. **独立的真实来源协议。** 后续只接收受信源应用给出的版本、用途、当次绑定、轮次、有效期、有限状态和三个整数。旧合成帧或自报 approved 位绝不能切换为真实源。失败不可携带任何计数。成功须满足 `0 ≤ rows ≤ 256`、`0 ≤ marked_owned ≤ rows`、`0 ≤ adjacent_ties ≤ max(0, rows−1)`。展示前再核对作用域和生命周期，拒绝串轮、重放、过期、换绑及撤销。真实计数不限于 3/2/1；本适配器不适用。
4. **权限不能升级。** 临时统计同意只覆盖这次统计和展示。不授予目录枚举、读取文件、写入、覆盖、删除、重登记、解除关联、刷新、导出、备份、挂载或执行能力。不持久化任何授权，不把结果写入任务或工作区权限状态，不在日志、遥测或恢复状态中保存。新的目的必须另行由用户选择和确认。

## 离线复验

依赖 [workspace-ingress](../workspace-ingress/) 的已核验版本 `24ab3e7bd43b560ef10c5ba0335ac4cb114f3e95`。不依赖 Flutter、原版数据库或外部库。Rust 1.85.1 下在此目录执行：

```sh
cargo fmt --all -- --check
cargo test --locked --offline
cargo test --locked --offline --release
cargo clippy --locked --offline --all-targets -- -D warnings
cargo clippy --locked --offline --target aarch64-linux-android --lib -- -D warnings
cargo build --locked --offline --target aarch64-linux-android --release --lib
```

[内部核验](src/tests.rs)逐字比对原始帧；416 处单比特变异中，131 处本身仍有合法结构，但与批准的内置参考不一致，全部拒绝。另对三个计数各穷举 65,536 个值，防止错误回放被当作正确计数。[宿主测试](tests/host.rs)区分明确点击与未点击，覆盖取消、重复、过期、失活、换绑、跨会话隔离和 65,535 轮耗尽。ARM64 只编译 Rust 库，不表示已导出、打包、安装或在设备运行。
