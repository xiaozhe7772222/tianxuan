# 已登记运行时目录：元数据身份与生命周期

`registered_target` 只回答：**可信宿主交来的这些观察，是否仍与同一登记、同一批对象和同一轮回调相符？** 一致不等于文件可读，更不代表进入了 chroot、获得授权、工作区可写或运行环境健康。没有路径、句柄、命令、文件读写、时钟、系统设置、权限申请、设备访问、FFI 或回执解析，也不生成 `Report::Supported`、运行报告或 UI 状态。

## 为什么要单独比较入口与已持有对象

在 `c2a3a33da0a6b6e12c11581f65b29fa9f189f458` 的 runtime-core（树 `45c2d2f938946f089d1a4356a64c81092d4378b3`）中：

- `src/chroot_probe.rs:12–104,194–304`（blob `cbcc72b88649442666fb8fa1c9e5ae19656f7d5f`）对已持有目录和文件检查设备号、inode、类型、链接存活，并比较文件版本和授权。旧对象仍可存活，**仅看旧对象**无法证明登记入口目前仍指向它。
- `src/chroot_probe/receipt.rs:35–84`（blob `de32b41bb81856e00b1a5e22afb7c491ccb0ff0e`）的只读回执不含本次绑定、授权轮次或回调所有权。它不能作为本模型的输入。原探测器、JSON、普通示例报告、APK 入口都没有改动或被调用。

**上游 v0.46.0 对照**：`4fd6a503b33ec1888824957bfdbbd71735716024`。前两行分别在 feature/developer、runtime 模块，后续均在 runtime。下列保护是新增约束，不是声称旧实现已经具备。

| 位置 | Git blob | 原行为与边界 |
| --- | --- | --- |
| `DeveloperViewModel.kt:62–63,328–340` | `638571c1f5a244fa771fcee8d4b8ab01b44e383a` | 成功更新健康状态；异常分支提示失败但该处未清空上一次健康值。新轮一开始即淘汰旧比较，失败或取消不得复用。 |
| `LinuxRuntimeImpl.kt:490–492,822–835,869–873` | `49b6732901a9c15db49c785926ac472d7d79ac44` | 旧检查可回落到活动发行版，清理另有初始化与活动约束。此处必须显式给出单一登记；清理开始时停用，不接管锁或清理动作。 |
| `RuntimeHealthChecker.kt:13–61,92–103` | `802fec4e1942be11ee2d7470ed904336112e4c1a` | 旧检查还涉及 PRoot、架构和工作区写标记。此处不执行、不试写、不合成健康结论。 |
| `rootfs/RootfsValidator.kt:11–43,56–89` | `cec8ea20c99d63b5f55702356225cebbff2e5b5c` | 旧检查允许两个发行版文件位置，并另作可执行链校验。此处只接受登记的那一个来源，不自行追踪链接、推断归属或改查另一处。 |
| `privilege/PrivilegeManager.kt:27–40,59–103` | `ef580636e89164163d75f5003a14180769c6b275` | 首选、实际和校验状态分离。设备状态或上次偏好不能代替当前已限定的授权观察。 |
| `StorageActivityGate.kt:3–24` | `17da8a636b52f4fbcf23e9ce15249254d6372efe` | 原活动与清理互斥。这里只作证据失效处理，不能保证与宿主的 I/O 原子互斥。 |

## 输入逐项约定

| 字段 | 要求 |
| --- | --- |
| `Generation`、`Snapshot.generation` | 宿主为进程、登记、目标或命名空间的新生命周期单独创建对象；用对象身份匹配，不能用同名、旧标识或相同数值代替。只允许一次与该代相符的绑定尝试，包括基线失败；外代样本不能消耗本代。 |
| `serial` | 同一生命周期内可信宿主串行提供的非零 u64 序号；每次严格增大，不能重放、倒退或回绕。不是时间或凭据，不能用新序号包装旧内容。 |
| `selection` | 与独立给出的 `Registration` 全字段一致：标签、天玄发行版 ID、来宾 ID、目录设备号和 inode、文件来源 Etc 或 UsrLib、文件设备号和 inode。缺失或不一致均停止。 |
| `access` | 仅比较同一登记已有的 `RegisteredChrootRead` 和非零 epoch。Checking、Denied、Revoked、OtherBackend、异登记、换轮次分别处理。没有获取授权的路径。 |
| `rootfs.retained`、`rootfs.selected` | 同时要求可信宿主分别确认持有对象与当前登记入口为有效目录，且两者分别匹配登记对象。 |
| `release.retained`、`release.selected` | 同样分别确认两个观察为登记的普通文件。四个位置均独立区分未确认、缺失、未解决间接引用、错误类型、设备号或 inode 不同。不得把持有身份复制成当前入口证据。 |
| `revision` | 宿主须确认文件版本一致；两侧冲突或无法确认时传 None。比较字节数、mtime 秒和纳秒、ctime 秒和纳秒。字节数至多 8192，纳秒 0–999999999。零长度本身不能说明有 ID；这些字段不是内容哈希。 |

## 生命周期

1. `Guard::bind` 接受独立预期登记、预期生命周期、当前基线。外代直接拒绝；同代只能尝试一次。成功仅建立本地比较基准。
2. `begin` 使用新观察，替换原轮次并返回不可复制的 `Pending`。调用方同步清空旧显示。取消、失败或证据不足时丢弃 Pending；后来的操作必须另起一轮。
3. `finish` 消费该 Pending 并再比一次，返回不含检查结果的 `Compared`。每次使用均需 `recheck` 和新观察。其他实例、旧轮次的回调先被拒，不能改动当前序号或关闭另一实例。
4. 可信宿主须在没有回调时也用 `observe` 提交独立变化，用 `stop` 通知重启、注销、目标替换、授权变化、命名空间变化、清理、过期、销毁。**不能把撤权仅夹带在过期回调中。** 任何本轮身份、版本、序号或访问异常都永久关闭本实例，保留第一次原因；A→B→A 即使恢复原值也不能复活。
5. 未知归属或存活情况一律标为未确认。若宿主漏报中间变化、错误复用同代、伪造观察或把旧样本重新编号，纯模型无法独立发现。它不处理磁盘竞态、目录包含性、实际授权、原子快照、签名、挂载隔离或超时计时；所有这些仍由可信宿主另行保证。不得把成功比较当成执行凭据。

## 离线复核

在此 crate 用 Rust 1.85.1，仅运行新模块的合成测试。Clippy 编译其他测试但不执行；Android 目标仅编译，未运行设备测试。

```sh
cargo fmt --check
cargo test --locked --offline --test registered_target
cargo test --locked --offline --release --test registered_target
cargo test --locked --offline --doc registered_target
cargo clippy --locked --offline --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --offline --no-deps
cargo check --locked --offline --target aarch64-linux-android --test registered_target
cargo build --locked --offline --release --target aarch64-linux-android --lib
```

主机 debug/release 分别 17/17，另有 1 项防止二次消费 Pending 的编译拒绝测试。测试覆盖登记八项分别错配、四个对象位置分别替换/缺失/间接引用/类型错误、版本五项变化及输入边界、同名换代、重复绑定、撤权、序号耗尽、旧或跨实例回调、运行中入口 A→B→A 以及全部八类停止原因。没有运行原来依赖文件句柄的探测测试。
