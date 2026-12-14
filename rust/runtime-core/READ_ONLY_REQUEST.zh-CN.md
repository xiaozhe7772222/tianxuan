# 已确认 chroot 的只读、非交互请求：旧行为、修正与观测

`read_only_request` 是纯 Rust 检查器。它只比较已登记的发行版 ID 读取请求、可信宿主提供的上下文与独立观测，不构造命令、接收脚本文本、启动进程、访问设备、申请权限或修改文件。**通过预检不是执行授权；没有观测的字段不得用请求值补齐。** 这一项不是任意 ShellCommand 的迁移。

## 1. v0.46.0 原始分流点

基准：[4fd6a503b33ec1888824957bfdbbd71735716024](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)。以下相对路径在 `runtime/src/main/java/top/wkbin/tianxuan/runtime/` 下。

| 文件和行 | Git blob | 追踪结果 |
| --- | --- | --- |
| shell/ShellCommand.kt:3–21 | bd30d52b61b1b7c693202e950380b0f026c8854b | 七个原始构造字段，见下表。 |
| LinuxRuntimeImpl.kt:494–561、724–751、899–903 | 49b6732901a9c15db49c785926ac472d7d79ac44 | 活动门、Ready 检查、选择发行版和挂载、解析兼容布局，最后才读 effectiveMode。仅 ROOT 选 chroot；其他模式或无管理器走 PRoot。 |
| proot/ChrootCommandBuilder.kt:32–79 | a89b64275cb23a55ae804710ae0b03424e3bd4e7 | 接收 rootfsDir、command、workspaceDir、homeDir、optDir、tmpDir、attachmentsDir、mounts。内含宿主挂载准备、目录创建与来宾登录 shell；对 command 只取 commandLine。 |
| shell/ShellExecutor.kt:5–13 | 5a090ccf69cb72745eb6e3954886fda771973991 | command、宿主 workingDirectory（默认 null）、environment（默认空）、timeoutMs、onOutput；不能把可空的宿主目录与来宾 ShellCommand.workingDirectory 合并。 |
| shell/ProcessShellExecutor.kt:19–117、124–195 | f9ccea13964b2e6650bcb0f1f6fbdf35eddc705d | 可选宿主目录、两次环境叠加、关闭 stdin、并行排水、主计时、取消、输出截断与清理。 |
| shell/CommandResult.kt:8–19 | 698a3be32150aa485f04dfde2372ae8eed788310 | exitCode、stdout、stderr、durationMs、timedOut、aborted。isSuccess 要求退出码 0 且两个标志均否。 |
| RuntimePathManager.kt:69–72、209–247 | c0d33686babd7cd96308082e04907e1fc3e31ba3 | 即便调用方传空宿主覆盖，也会运行默认的宿主环境准备逻辑，包括目录与库副本处理。 |
| proot/ProotCommandBuilder.kt:23–74、158–190 | 9961553b7e9e4ae52c1d151d652a3e019428ddc0 | 对照：PRoot 计划显式采用工作目录、合并环境、处理 forcePty 和可选模拟器。不可把这些行为推给 chroot。 |
| StorageActivityGate.kt:4–24 | 17da8a636b52f4fbcf23e9ce15249254d6372efe | 运行活动与清理互斥。新的检查器只能核对快照，不代替真实活动计数和锁。 |
| privilege/PrivilegeManager.kt:27–134、176–217 | ef580636e89164163d75f5003a14180769c6b275 | 首选、实际模式、状态、授权检查分开。旧 execute 所用 effectiveMode 单值不足以证明当前请求获准。 |

### 七个字段逐项对应

| 原字段和默认值 | 旧 ROOT 分支的可见行为 | 本次明确修正或限制 |
| --- | --- | --- |
| commandLine：必填 String | 作为来宾登录 shell 输入，启动前还可能创建和挂载目录。 | 只接受 Operation::ReadRegisteredReleaseId，不接受字符串命令。其他操作拒绝；不准备新挂载、不允许写入。 |
| workingDirectory：/root | 旧 chroot builder 不读该字段；execute 也不传宿主工作目录。挂载 /root 或设置 HOME 都不证明实际 cwd。 | 请求必须显式为 /tmp；不把 /root、别名、路径归一化结果替代它。单独比对来宾实际物理目录。 |
| environment：空 Map | 旧 ROOT 分支不采用调用方来宾环境；固定向来宾提供四个初始值，见下节。宿主覆盖传空并不等于没有宿主默认变量。 | 只允许清空继承后精确提供 HOME、PATH、TIANXUAN_PROBE 三对值。顺序不限，重名、遗漏、改值或额外变量均拒绝。只核对这些键及附加项存在性，不接收任意环境快照。 |
| timeoutMs：30,000 毫秒 | 传递给执行器，用于主进程等待，不是整个启动与排水的严格总限时。 | 仅检查 1–30,000 毫秒（含端点），不自动改写、截断或实际启动计时。更长构建任务不在此范围。 |
| onOutput：null | 传给执行器，stdout/stderr 两路均可能并发调用它。 | 只接受无回调模式，不传送原始 stdout/stderr；不能拿来做构建日志流。 |
| useQemuCompatibility：false | 开启时先检查偏好、独立 guest 与模拟器；ROOT 分支用了新的 rootfsDir 和 optDir，却没有传递 emulatorBinary。 | true 明确拒绝，不把跨架构请求当普通 ARM64 读取。 |
| forcePty：false | ROOT builder 未采用；外层 ProcessBuilder 分开 stdout/stderr 并尝试关闭 stdin。不能由此证明各 fd 的 TTY 状态。 | true 明确拒绝；interactive、provide_stdin 也必须为 false。三路 TTY、是否分配 PTY 和 stdin 是否关闭分别观测。 |

### 环境、输出与时间的分层

- 旧宿主执行器清空环境，再加入无参数的 RuntimePathManager.hostProcessEnvironment()，最后才合并调用方覆盖。无参数时固定提供 TMPDIR、TMP、TEMP、PROOT_TMP_DIR；按已有文件条件提供 PROOT_LOADER、PROOT_LOADER_32、LD_LIBRARY_PATH。此处没有 rootfs 参数，因此不设置 PROOT_L2S_DIR；有发行版/目录参数的其他路径不能混为一谈。
- 旧 chroot 来宾在登录 shell 启动前的固定值为 HOME=/root、PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin、TERM=xterm-256color、LANG=C.UTF-8。它们是传入值，不是对登录脚本之后实际环境的观测。TERM 也不是终端设备证明。
- 旧执行器单流保存前 2 MiB、每次读取 16 KiB，连续 8 次回调失败后停用回调但继续排水；正常退出后排水等待 5 秒，若超时两路结果取空。主计时超时返回 124，timedOut=true、aborted=false，终止等待及分别回收两路输出各有 1 秒窗口。调用方取消直接重抛，不等同返回 aborted=true。durationMs 含准备与排水，不能单凭大于 timeoutMs 认定超时。新模型不移植这些执行副作用。

## 2. 目标、授权与结果不可串用

1. Subject 绑定已登记的精确 rootfs、来宾标识和 release 对象（见[只读句柄契约](REGISTERED_CHROOT_READ.zh-CN.md)）、来源 Origin、非零 request_id、非零 epoch。Synthetic、DirectDevice、Application 互不替代。宿主负责身份真实性、请求唯一性、授权改变时更新 epoch，不能信任来自 UI 或脚本的标签。
2. check_request 要求后端为 RootChroot、当前权限明确覆盖这项具名读取、运行时已就绪且不在清理。元数据读取授权 MetadataOnly 不能升级为进入 chroot 的授权；仅确认设备已 Root 或提交 JSON 回执也不满足。当前快照有变化或任一未知值不能默认为允许。
3. 计划只保存精确 Subject 和时间预算，其余参数由固定白名单重建。Plan::requested 返回规范化的**请求**；Plan::compare 消耗计划，复核当前上下文和观测来源。比较失败只返回字段或边界错误，不回显未验证字符串。
4. 所有观察值独立提供。环境的 Unknown、Absent、Observed 分别是未读取、明确缺失和实际观测。任一已观测冲突返回 ObservationMismatch；只要一个未知即 Incomplete。AllNamedFields 仅表示这 19 项均有相符观测，不能证明来源真实、其他能力可用或可再次执行。额外环境变量存在即不满足此窄比较条件；不能反推其一定来自宿主继承。
5. 无命令生成器、系统调用、真实挂载、目录写入、执行器、全局凭证、业务回调或权限申请。实际权限控制、撤权中止、限时、来宾目录与环境设置、输出排水及来源证明仍由受信任的宿主负责。不得把普通 App 的未授权失败替换为自动提权、另选发行版或回退重试。

## 3. OnePlus 直接基线不是应用端结果

负责人另行完成的一次已获准、已登记 Operit Ubuntu 直接基线使用固定非交互 POSIX 读取；普通 shell UID 2000 的相同固定入口被拒绝。下列设备信息仅记录被告知的证据，不表示本模块发起了调用，亦不制造实际设备的 Subject、授权编号或执行回执。未声明来宾已回读的环境变量按未知保留。

| 观测字段 | 计划所需或期望 | 直接基线已有证据 |
| --- | --- | --- |
| chroot_entered | true | 获准直接入口成功；普通 UID 2000 被拒绝，二者不是同一次结果。 |
| physical_cwd | /tmp | 实测物理目录 /tmp。 |
| os_id | 精确匹配登记的 expected_os_id | 实测 ubuntu。 |
| home | HOME=/tmp | 明确传入 /tmp；来宾回读未知。 |
| path | PATH=/usr/bin:/bin | 明确传入 /usr/bin:/bin；来宾回读未知。 |
| probe_marker | TIANXUAN_PROBE=controlled | 明确传入 controlled；来宾回读未知。 |
| extra_environment | 不允许附加变量 | 清空继承后传入上述三项；来宾其余变量没有枚举。 |
| interactive | false | 非交互。 |
| stdin_tty | false | 实测 false。 |
| stdout_tty | false | 未测。 |
| stderr_tty | false | 未测。 |
| pty_allocated | false | 未要求 PTY；没有独立分配状态观测。 |
| stdin_closed | true | 未测；不是 TTY 不等于关闭。 |
| mounted | false，新建挂载不在范围 | 未单独核对挂载变化。 |
| wrote | false | 直接操作按只读执行，未写入；不代表验证过写权限。 |
| exit_code | 0 | 此处未引用具体数值，不以文字「成功」代填原始返回码。 |
| timed_out | false | 未单独记录。 |
| aborted | false | 未单独记录。 |
| duration_ms | 非负 | 未单独记录。 |

实际直接基线的环境、TTY 等证据不完整，不能报道为 19 项全部通过。新应用、Flutter 桥、受信执行器和设备端回执仍须另验。测试中的类似数据只是**合成的有限观测样式**，不是从设备导出的快照。

## 4. 合成验证

Rust 1.85.1。以下命令从 crate 目录执行。使用自定义 CARGO_TARGET_DIR 时，最后三条命令的输出路径采用同一目录。

```sh
cargo fmt --check
cargo test --locked --offline --test read_only_request
cargo test --locked --offline --all-targets
cargo test --locked --offline --release
cargo clippy --locked --offline --all-targets -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --offline --locked
cargo check --locked --offline --target aarch64-linux-android --tests
cargo build --locked --offline --release --target aarch64-linux-android
out=${CARGO_TARGET_DIR:-target}
rustc --test --emit=obj --crate-name tianxuan_readonly_synthetic --edition 2021 --target aarch64-linux-android --extern tianxuan_runtime_core="$out/aarch64-linux-android/release/libtianxuan_runtime_core.rlib" tests/read_only_request.rs -o "$out/chroot-read-aarch64-tests.o"
readelf -h "$out/chroot-read-aarch64-tests.o"
nm --demangle "$out/chroot-read-aarch64-tests.o"
```

新增 12 项主机测试，包括 256 个受限开关组合、三对变量的六种顺序、19 项分别构造缺失和冲突、撤权、登记错配与设备/应用来源隔离。全库主机 debug 和 release 各 86 项。Android 测试对象实测为 ELF64、AArch64、REL，并逐个核对 12 个测试函数符号。**交叉编译不等于在 ARM64 或 Android 上运行了这些测试。**
