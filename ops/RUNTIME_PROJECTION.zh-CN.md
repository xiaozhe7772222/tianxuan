# 运行环境面板能展示什么：只读证据逐项审计

**只有注册镜像读取回执、受限请求结果或 ADB 直接基线时，UI-8 的 `RuntimeEvidence?` 应保持 `null`。** 不把这些资料（包括拒绝）翻译成对本应用 Root、chroot 后端、项目或交互终端的判断。若另有当前项目、当前应用、同一轮次的可信宿主快照，按那个快照独立显示；没测的项保持未检测，不因这里的记录而改变。

这是跨分支的**静态对照**，不是 Flutter 接线、宿主权限实现或设备验收。沿用 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 的逐入口核读。复查使用以下固定版本，不能用不同版本的同名文件冒充。

- [运行时 #12 / 602a489](https://github.com/xiaozhe7772222/tianxuan/tree/602a489c0e220b5ce3b6cdfd7a66e1607aadb1e5/rust/runtime-core)：#11 登记对象回执、#12 具名读取请求、测试和两份字段说明。旧版开发者健康检查拆分见 [REGISTERED_CHROOT_READ](../rust/runtime-core/REGISTERED_CHROOT_READ.zh-CN.md)；旧 ROOT 分流、ShellCommand 七字段及环境差异见 [READ_ONLY_REQUEST](../rust/runtime-core/READ_ONLY_REQUEST.zh-CN.md)。
- [Flutter UI-8 / 0503acf](https://github.com/xiaozhe7772222/tianxuan/tree/0503acfcf0ab01ec559710c85a595a7b15423143/flutter/tianxuan_flutter_ui)：检查只读显示、IDE 绑定、合成测试和接入说明。不是拿 UI 测试的成功样例当设备结果。
- [独立平板记录 / ed24081](https://github.com/xiaozhe7772222/tianxuan/blob/ed240811e786a3af0f7bc2bfb37c577933d5731f/tablet_app/TABLET_0.1.1_AND_CHROOT.zh-CN.md)：第 5–7 行为预览 0.1.1；第 9–11 行为单独的获准 ADB 操作。不能将两段合成一次应用内调用。

## 一、面板与宿主边界

位置：`lib/src/runtime_capabilities.dart:3–136,178–248,264–305`、`lib/src/runtime_status.dart:3–89,103–138,248–296`、`lib/src/ide_shell.dart:76–105,132–135,152–214,481–485`。下表中「宿主另证」指需要由宿主独立提供，不能从后面的只读材料填入；「展示语义」是显示规则，不是授权决定。

| 字段或取值 | 边界 | 审计结论 |
| --- | --- | --- |
| `RuntimeEvidence.preferredPrivilege` | 宿主另证 | 仅来自用户首选，未知为空。不能从设备已 Root、后端名或上次调用倒推。 |
| `RuntimeEvidence.effectivePrivilege` | 宿主另证 | 当前应用真正生效的权限，未知为空。权限偏好、元数据可读和 ADB 身份都不满足。 |
| `RuntimeEvidence.privilegeStatus` | 宿主另证 | 当前应用的实际权限检查状态，缺省 notChecked。这里只读授权或拒绝不是应用权限状态机。 |
| `RuntimeEvidence.reportedBackend` | 宿主另证 | 宿主当前明确选择的项目执行后端；仅有环境或登记对象则为空。还需对应环境检测通过才确认显示。 |
| `RuntimeEvidence.observedAt` | 宿主另证 | 此轮宿主观测的时间，显示时转 UTC。未知留空，不能用提交时间、记录时间或耗时替代。 |
| `RuntimeEvidence.expired` | 宿主另证 | 整轮失效由宿主明确标记。构造默认 false 不是有效性证明。过期时抑制已确认后端和生效权限。 |
| `RuntimeEvidence.checks` | 宿主另证 | 不可变复制七维结果。缺省空表，缺键为 notChecked。不存在整个快照与存在快照但缺少某键不同。 |
| `IdeRuntimeStatus.owner` | 宿主另证 | 必须与当前工作区控制器同一对象。项目名、发行版、登记标签或 inode 一致不够。 |
| `IdeRuntimeStatus.evidence` | 宿主另证 | 可信宿主提供可空快照的监听源。需验证应用、项目、请求、代次、时间与事件顺序；不能传原始回执。 |
| `IdeRuntimeStatus.requestRefresh` | 宿主另证 | 可选无参只读更新请求，无宿主时不提供。回调完成不等于新快照，更不能触发授权、执行或安装。 |
| `HostPrivilege.application` | 展示语义 | 作为生效值时须宿主明确报告普通应用且状态为生效或降级。不需额外特权检查，也不是默认回退值。 |
| `HostPrivilege.shizuku` | 展示语义 | 生效或降级且本应用 Shizuku 检查通过才可确认。服务存在不够。 |
| `HostPrivilege.root` | 展示语义 | 生效或降级且本应用 Root 检查通过才可确认。ADB 成功不够。 |
| `PrivilegeStatus.notChecked` | 展示语义 | 尚未检查应用权限，不标为拒绝。 |
| `PrivilegeStatus.checking` | 展示语义 | 宿主正在检查；未过期时禁止重复请求，不据此确认生效权限。 |
| `PrivilegeStatus.active` | 展示语义 | 还需 effectivePrivilege；如为 Root 或 Shizuku，另需对应授权通过。不因读取成功而切换。 |
| `PrivilegeStatus.degraded` | 展示语义 | 明确降级，显示实际生效值或未确认。不主动选取别的权限或后端。 |
| `PrivilegeStatus.unavailable` | 展示语义 | 宿主确认当前权限不可用；不是所有文件或句柄缺失的统一结果。 |
| `PrivilegeStatus.failed` | 展示语义 | 权限检测本身失败；不是元数据格式错误或请求策略拒绝。 |
| `WorkspaceBackend.chroot` | 展示语义 | reportedBackend 明确为 chroot 且 checks.chroot 通过才确认；不等同于已登记镜像。 |
| `WorkspaceBackend.proot` | 展示语义 | reportedBackend 明确为 proot 且 checks.proot 通过才确认；其他方案失败不触发回退。 |
| `RuntimeCapability.root` | 宿主另证 | 本应用此时的 Root 授权。受限代理可读、设备 Root、普通 shell 被拒绝均不可替代。 |
| `RuntimeCapability.shizuku` | 宿主另证 | 本应用此时的 Shizuku 授权。独立于 Root、来宾和发行版。 |
| `RuntimeCapability.chroot` | 宿主另证 | 面向本应用当前场景的执行环境可用性；需单独定义并验证。一次指定文件读取不等于通用环境可用。 |
| `RuntimeCapability.proot` | 宿主另证 | 面向本应用的 PRoot 环境检测。未探测时不从 chroot 结果推出缺失或不可用。 |
| `RuntimeCapability.projectRead` | 宿主另证 | 当前项目的读取能力。读取来宾发行版元数据，不是读取当前项目文件。 |
| `RuntimeCapability.projectWrite` | 宿主另证 | 当前项目的写入能力。没有写入，不说明可写或不可写；不要为了面板自动试写。 |
| `RuntimeCapability.pty` | 宿主另证 | 独立的交互终端能力。非交互读取、某个 fd 非 TTY、静态 ELF 或纯 Rust 模型都不能证明。 |
| `CapabilityState.notChecked` | 展示语义 | 缺键的默认结果。整轮失效后未测项仍为未测。 |
| `CapabilityState.checking` | 展示语义 | 只给该维度的真实进行中检查。未过期快照有检查进行中时刷新按钮禁用。 |
| `CapabilityState.passed` | 展示语义 | 该维度独立通过，使用该项自己的正面标签；不是其他维度或后续动作的通行证。 |
| `CapabilityState.denied` | 展示语义 | 对该能力的明确未授权，不等于任意 denied 回执。 |
| `CapabilityState.unavailable` | 展示语义 | 该能力明确不可用，不等于 missing 记录或未检测。 |
| `CapabilityState.failed` | 展示语义 | 该项检测出错，与明确拒绝或不可用分开。 |
| `CapabilityState.expired` | 展示语义 | 单项失效或整轮失效时的既有检测项。不得继续用于肯定判断。 |

**宿主仍须补足的关联。** UI-8 的 `RuntimeEvidence` 本身没有应用身份、项目 ID、请求号、来源与授权代次。IDE 只检查控制器对象身份；同一绑定下 `_RuntimeMonitor._updated` 忽略相同快照对象，但不能判断新对象是否装着旧结果。刷新失败只是提示，不抹去先到的新快照；撤权、换项目或结果失效需要宿主清空或正确更新。标题的过期、检测中、降级、确认后端及普通提示有显示优先级，不代表联动授权。

相关合成测试：`test/runtime_capabilities_test.dart:10–83,122–294` 分开验证默认、授权、环境、过期和无点击；`test/runtime_status_test.dart:29–42,94–341,454–508` 覆盖合成 Root 报告、刷新、旧监听、同名项目、重复通知和首次显示前切换。测试中的 `_rootReport` 并非真实宿主数据。

## 二、登记镜像回执：一项能力，不能补出其他能力

位置：`src/chroot_probe.rs:8–35,92–151,219–304`、`src/chroot_probe/receipt.rs:5–84`、`tests/fixtures/chroot-read-v1.ndjson:1–17`。以下「不直投」表示不得直接赋给面板字段或推导任一能力的正、负结论。可信宿主可以把它作为该窄操作的独立诊断，但不能直接作为当前应用与项目的凭证。

| 字段或取值 | 边界 | 审计结论 |
| --- | --- | --- |
| `Receipt.schema` | 不直投 | tianxuan.registered_chroot_read.v1 仅是编码版本，不是签名或宿主来源。 |
| `Receipt.capability` | 不直投 | 只表示 read_registered_os_release_id，不是当前项目的 projectRead。 |
| `Receipt.status` | 不直投 | supported、missing、denied 的作用域仅限本次元数据读取。 |
| `Receipt.verifiedBackend` | 不直投 | 成功时为 registered_chroot，指来源类型；不是已选执行后端或进入来宾的证明。否则为空。 |
| `Receipt.identity` | 不直投 | 仅成功时存在的登记身份，不携带应用、项目、请求和授权代次。 |
| `Receipt.identity.registrationLabel` | 不直投 | 非路径标签，不作为项目名称、项目身份或应用身份。 |
| `Receipt.identity.distroId` | 不直投 | 天玄的发行版键。不能用作已观测来宾 ID。 |
| `Receipt.identity.osId` | 不直投 | 唯一匹配的登记来宾 ID。不证明架构、版本、运行就绪或工作区。 |
| `Receipt.identity.rootfs` | 不直投 | 已登记目录对象，不证明可执行或已进入。 |
| `Receipt.identity.rootfs.device` | 不直投 | 目录的内核设备号字符串，不是 Android 设备序列号。 |
| `Receipt.identity.rootfs.inode` | 不直投 | 目录的非零对象号字符串，不作跨重启身份或授权凭据。 |
| `Receipt.identity.release` | 不直投 | 已登记发行版文件，不是当前项目文件。 |
| `Receipt.identity.release.source` | 不直投 | 明确的 etc 或 usr_lib 来源，不能查找替代路径。 |
| `Receipt.identity.release.device` | 不直投 | 文件设备号字符串。保持精度，不能当作设备身份。 |
| `Receipt.identity.release.inode` | 不直投 | 文件非零对象号字符串，不能证明同一挂载命名空间。 |
| `Receipt.reason` | 不直投 | 成功为空，其他情况是本检查的受限原因。不展示原始路径、凭据或异常。 |
| `Outcome.supported` | 不直投 | 仅说明读取对象和登记 ID 一致。没有启动应用后端，不能填入 checks.chroot 或 reportedBackend。 |
| `Outcome.missing.registration` | 不直投 | 没有指定登记，并非设备缺少 chroot 或 PRoot。 |
| `Outcome.missing.directory_handle` | 不直投 | 没有提供已登记目录的句柄，不是项目读取被拒。 |
| `Outcome.missing.release_handle` | 不直投 | 没有提供已登记文件的句柄，不是来宾不可用。 |
| `Outcome.missing.release_id` | 不直投 | 未取得 ID，不等于操作系统不存在或目录不可访问。 |
| `Outcome.denied.not_authorized` | 不直投 | 当前读授权未满足。检查中、撤权或拿不到获准句柄均可产生，不能直接判断本应用 Root 被拒。 |
| `Outcome.denied.wrong_backend` | 不直投 | 授权描述指向其他来源，不擅自选择任何执行后端。 |
| `Outcome.denied.different_registration` | 不直投 | 与查验对象不是同一登记，不回退到其他镜像。 |
| `Outcome.denied.authorization_changed` | 不直投 | 检查期间授权变化；拒绝该结果。不能将该原因直接当作整轮应用状态。 |
| `Outcome.denied.wrong_directory` | 不直投 | 目录类型或身份不符，不是工作区路径测试。 |
| `Outcome.denied.wrong_release_file` | 不直投 | 文件类型或身份不符，不是项目文件权限测试。 |
| `Outcome.denied.metadata_unavailable` | 不直投 | 未能取得所需元数据，不等于未获 Root。 |
| `Outcome.denied.oversized` | 不直投 | 超过读取上限，不是当前项目不可读。 |
| `Outcome.denied.unreadable` | 不直投 | 指定文件本次读取失败，不是整个环境不可用。 |
| `Outcome.denied.changed_during_read` | 不直投 | 对象或元数据在读取中变化，该结果不能复用。 |
| `Outcome.denied.malformed_release` | 不直投 | 文本、格式或唯一性不合要求，不表示权限检测失败。 |
| `Outcome.denied.unexpected_release_id` | 不直投 | 实际 ID 与登记不符，不自动切换目标。 |

## 三、受限读取：预检、观测与拒绝各自的含义

位置：`src/read_only_request.rs:84–157,180–295,297–449`。这是对**一种**非交互读取的检查器，没有通用脚本入口。即便来源标为 Application、19 项均有观测且全部符合，仍无独立的应用授权、当前项目身份或通用后端验证。枚举标签不能自证真实性。

| 字段或取值 | 边界 | 审计结论 |
| --- | --- | --- |
| `Subject.registration` | 不直投 | 绑定登记、目录与发行版文件对象；不替代应用或项目身份。 |
| `Subject.origin` | 不直投 | 必须与当前上下文及观测来源一致；不能把直接设备和应用来源互换。 |
| `Subject.request_id` | 不直投 | 非零请求号，由宿主保证唯一性，不证明请求属于哪个工作区。 |
| `Subject.epoch` | 不直投 | 非零授权代次，登记或权限变化需更新；不是 UTC 检测时间。 |
| `Origin.Synthetic` | 不直投 | 测试样式，不能升级为实际设备或应用观测。 |
| `Origin.DirectDevice` | 不直投 | 独立设备入口，不能填入本应用状态。 |
| `Origin.Application` | 不直投 | 仅声明调用来源。仍需可信宿主核验应用、项目、请求和代次。 |
| `Context.subject` | 不直投 | 预检和比较时核对同一登记、来源、请求与代次。 |
| `Context.backend` | 不直投 | 受限读取的预检约束，不是受信任应用当前选择后端的独立回报。 |
| `Context.authority` | 不直投 | 只涉及该具名读取，不是一般 Root 权限。 |
| `Context.availability` | 不直投 | 预检快照，不是整个应用、项目或服务健康度。 |
| `Backend.RootChroot` | 不直投 | 仅符合该请求所需的后端类型；不填 WorkspaceBackend.chroot。 |
| `Backend.Other` | 不直投 | 其他类型统合值，不能推断为 PRoot。 |
| `Backend.Unknown` | 不直投 | 无确认则拒绝具名计划，不推断不可用。 |
| `Authority.Checking` | 不直投 | 该读取的授权检查中，不等于本应用 Root 检查中。 |
| `Authority.ActiveForNamedRead` | 不直投 | 只覆盖具名读取，不授权任意命令或工作区操作。 |
| `Authority.MetadataOnly` | 不直投 | 元数据范围，不能扩为进入来宾。 |
| `Authority.Denied` | 不直投 | 本次读取权限不满足，不表示本应用的权限被拒。 |
| `Authority.Revoked` | 不直投 | 本次读取授权撤销；宿主须更新关联代次及相关报告。 |
| `Availability.Ready` | 不直投 | 读取的预检条件成立，不等于项目就绪。 |
| `Availability.NotReady` | 不直投 | 此次预检不能继续，不能给七维检查批量写入失败。 |
| `Availability.StorageCleanup` | 不直投 | 清理互斥条件，不是授权检测结论。 |
| `Operation.ReadRegisteredReleaseId` | 不直投 | 固定来宾发行版标识读取，不是当前工作区读取。 |
| `Operation.Unsupported` | 不直投 | 非允许操作；不是整个后端不可用。 |
| `Request.subject` | 不直投 | 目标绑定，不是工作区控制器。 |
| `Request.operation` | 不直投 | 必须是指定读取，无任意命令。 |
| `Request.working_directory` | 不直投 | 只接受 /tmp。请求值不等于实测 cwd。 |
| `Request.clear_environment` | 不直投 | 要求清空继承。不能证明最终环境没有额外项。 |
| `Request.environment` | 不直投 | HOME、PATH、TIANXUAN_PROBE 固定三项输入，不代填回读。 |
| `Request.timeout_ms` | 不直投 | 在 1 至 30000 毫秒内的请求预算，不是耗时或观测时间。 |
| `Request.output_callback` | 不直投 | 必须关闭，不是输出成功的证明。 |
| `Request.use_qemu_compatibility` | 不直投 | 必须关闭，不验证 ARM64 运行能力。 |
| `Request.force_pty` | 不直投 | 必须关闭，不说明 PTY 可用或不可用。 |
| `Request.interactive` | 不直投 | 必须关闭，不能代替交互终端测试。 |
| `Request.provide_stdin` | 不直投 | 必须关闭，不证明 fd 0 已关闭或不是 TTY。 |
| `Request.request_mounts` | 不直投 | 不许可新挂载；不表示所有挂载均不存在。 |
| `Request.request_writes` | 不直投 | 不许可写入；不表示项目不可写。 |
| `Plan.subject` | 不直投 | 计划保留的主体，不授予权限或生成启动命令。 |
| `Plan.timeout_ms` | 不直投 | 预检接受的预算，不是执行计时器。 |

### 独立观测和比较

`Observed` 的 19 个键逐一对应 `Field` 的同序枚举；缺失标记与已观测冲突不能混用。`tests/read_only_request.rs:411–465` 是合成来源隔离与部分字段样式，不是设备导出的回执。

| 字段或取值 | 边界 | 审计结论 |
| --- | --- | --- |
| `Observed.chroot_entered` | 不直投 | 只对本次操作是否进入来宾作比较，不是当前项目的通用后端证据。 |
| `Observed.physical_cwd` | 不直投 | 来宾物理目录是否 /tmp，不是当前项目路径。 |
| `Observed.os_id` | 不直投 | 检查是否与登记的来宾 ID 一致，不是版本或架构检查。 |
| `Observed.home` | 不直投 | 只比较 HOME 的实际观测，不读项目或用户主目录。 |
| `Observed.path` | 不直投 | 只比较 PATH 的实际观测，不代表可执行工具已安装。 |
| `Observed.probe_marker` | 不直投 | 只比较合成标记，不证明应用收到回包。 |
| `Observed.extra_environment` | 不直投 | 是否存在附加变量；不凭请求值判定，也不接收任意环境内容。 |
| `Observed.interactive` | 不直投 | 本次是否交互，不代表可启动交互会话。 |
| `Observed.stdin_tty` | 不直投 | 仅标准输入是否为终端，不能推出是否关闭或其他文件描述符状态。 |
| `Observed.stdout_tty` | 不直投 | 仅标准输出是否为终端，独立于 stdin。 |
| `Observed.stderr_tty` | 不直投 | 仅标准错误是否为终端，独立于 stdout。 |
| `Observed.pty_allocated` | 不直投 | 本次是否分配 PTY，不等于一般 PTY 能力检测。 |
| `Observed.stdin_closed` | 不直投 | 本次标准输入是否关闭，与是否为 TTY 分开。 |
| `Observed.mounted` | 不直投 | 本次是否挂载，不判断既有挂载或项目可用性。 |
| `Observed.wrote` | 不直投 | 本次是否写入，不是项目写权限检查。 |
| `Observed.exit_code` | 不直投 | 本次退出码，不能单独确认成功、应用权限或后端。 |
| `Observed.timed_out` | 不直投 | 该次是否超时，不能由耗时字段推算。 |
| `Observed.aborted` | 不直投 | 该次是否中止，不能由权限状态倒推。 |
| `Observed.duration_ms` | 不直投 | 非负耗时，不是 observedAt。 |
| `Value.Unknown` | 不直投 | 尚未回读指定环境项，保留未知。 |
| `Value.Absent` | 不直投 | 实测该项缺失，是与目标的冲突，不等于未知。 |
| `Value.Observed` | 不直投 | 已回读该项，仅作逐值比较。 |
| `Comparison.subject` | 不直投 | 该次比较的主体，只供可信宿主关联。 |
| `Comparison.observed` | 不直投 | 此次实际观测集合，不是通用授权或检查结果字典。 |
| `Comparison.coverage` | 不直投 | 是否具名字段均存在且相符，不是 UI 的 success 标志。 |
| `Coverage.Incomplete` | 不直投 | 至少一项未观测，不能用请求补齐，更不能标成未获授权。 |
| `Coverage.AllNamedFields` | 不直投 | 只表示规定的 19 个具名值均有观测且相符，不验证来源真实性或其余能力。 |

### 拒绝分支不能冒充真实能力检测

`Rejection` 只表示该请求、上下文或观测未通过检查，不能将策略拒绝输出机械投影成面板的 denied、unavailable 或 failed。

| 字段或取值 | 边界 | 审计结论 |
| --- | --- | --- |
| `Rejection.RegistrationMismatch` | 不直投 | 登记不同，丢弃本次结果。 |
| `Rejection.OriginMismatch` | 不直投 | 来源不同，不能跨入口复用观测。 |
| `Rejection.RequestMismatch` | 不直投 | 请求号不同，不能当作当前请求的回包。 |
| `Rejection.EpochMismatch` | 不直投 | 代次不同，不能沿用过时授权。 |
| `Rejection.BackendNotConfirmed` | 不直投 | 该读取未确认后端类型，不自动设置或切换引擎。 |
| `Rejection.ScopeNotConfirmed` | 不直投 | 该具名读取未确认授权，不等于本应用 Root 被拒。 |
| `Rejection.RuntimeNotReady` | 不直投 | 该快照不满足就绪条件，不判定所有能力不可用。 |
| `Rejection.StorageCleanup` | 不直投 | 存储清理中，不表示读取被永久拒绝。 |
| `Rejection.UnsupportedOperation` | 不直投 | 不允许其他操作，不是整个后端不可用。 |
| `Rejection.WrongDirectory` | 不直投 | 请求目录与白名单不符，不是实测项目目录错误。 |
| `Rejection.EnvironmentInheritance` | 不直投 | 请求保留继承环境，与固定计划不符。 |
| `Rejection.WrongEnvironment` | 不直投 | 输入变量集合不符，不是来宾实测失败。 |
| `Rejection.TimeoutOutOfRange` | 不直投 | 预算不合规，不是执行超时。 |
| `Rejection.OutputCallback` | 不直投 | 请求输出回调不在本范围，不判断是否能流式输出。 |
| `Rejection.Emulation` | 不直投 | 请求模拟执行不在本范围，不判断架构兼容性。 |
| `Rejection.Pty` | 不直投 | 请求强制 PTY 不在本范围，不是 PTY 检测失败。 |
| `Rejection.Interactive` | 不直投 | 请求交互不在本范围，不是终端不可用。 |
| `Rejection.Stdin` | 不直投 | 输入请求不在本范围，不是文件描述符检测失败。 |
| `Rejection.Mounts` | 不直投 | 请求挂载不在本范围，不判断现有挂载。 |
| `Rejection.Writes` | 不直投 | 请求写入不在本范围，不能将 projectWrite 标为 denied。 |
| `Rejection.ObservationMismatch` | 不直投 | 仅指向前表 Field 的某一项冲突；即使其他项未知也不能报告全部匹配。 |

## 四、OnePlus 直接基线与应用数据不能合并

**保留两份记录的粒度差异。** 运行时 #12 表按当时采用的保守口径，把合成变量的来宾回读写为未知。平板独立记录第 11 行明确补充「合成变量按预期仍可读」。因此在下表的**直接来源**中保留此项，不改写已提交的 #12 或合成夹具。未单独报告 HOME、PATH 的来宾回读和其余环境；也不能把 #11 概述中的「无 TTY」扩成三个文件描述符都已检测。

下表用 #12 的请求及具名观测对齐独立设备记录，不伪造 `Subject`、授权代次、原始返回值或应用快照。第 20 行是另外一次普通 UID 的拒绝，不与前一次许可操作拼成同一结果。

| 字段或取值 | 边界 | 审计结论 |
| --- | --- | --- |
| `Direct.chroot_entered` | 仅直接基线 | 已获准的 ADB 操作进入现有 Operit Ubuntu，不是预览应用发起。 |
| `Direct.physical_cwd` | 仅直接基线 | 物理工作目录实测 /tmp，不是当前项目目录。 |
| `Direct.os_id` | 仅直接基线 | 来宾 ID 实测 ubuntu。 |
| `Direct.home` | 仅直接基线 | HOME=/tmp 为输入，来宾回读未记录。 |
| `Direct.path` | 仅直接基线 | PATH=/usr/bin:/bin 为输入，来宾回读未记录。 |
| `Direct.probe_marker` | 仅直接基线 | TIANXUAN_PROBE=controlled 为请求值；平板记录确认合成变量按预期仍可读。没有应用端回读。 |
| `Direct.extra_environment` | 仅直接基线 | 清空继承后传入固定三项；未枚举最终来宾其他变量。 |
| `Direct.interactive` | 仅直接基线 | 固定非交互读取。 |
| `Direct.stdin_tty` | 仅直接基线 | 标准输入实测非 TTY。 |
| `Direct.stdout_tty` | 仅直接基线 | 未单独检测，保留未知。 |
| `Direct.stderr_tty` | 仅直接基线 | 未单独检测，保留未知。 |
| `Direct.pty_allocated` | 仅直接基线 | 未要求 PTY；没有独立分配状态观测。 |
| `Direct.stdin_closed` | 仅直接基线 | 未单独记录；非 TTY 不等于已关闭。 |
| `Direct.mounted` | 仅直接基线 | 未单独核对挂载变化。 |
| `Direct.wrote` | 仅直接基线 | 按只读方式执行，无写入操作；不证明文件系统权限或独立写审计。 |
| `Direct.exit_code` | 仅直接基线 | 记录说明直接调用成功，未引用具体数值，不代填 0。 |
| `Direct.timed_out` | 仅直接基线 | 未单独记录。 |
| `Direct.aborted` | 仅直接基线 | 未单独记录。 |
| `Direct.duration_ms` | 仅直接基线 | 未单独记录，不从时间戳推算。 |
| `Direct.shellDenied` | 仅直接基线 | 普通 Android shell UID 2000 尝试同一入口被拒，不是新应用 UID 的授权检查。 |

## 五、复验与限制

只需 Node 内置模块。以下路径分别指向已准备好的三个固定版本的干净目录。示例中环境变量指向各自的源码根，检验程序本身不联网、不调用 Git 或其他进程、不写文件。

```sh
node --test ops/verify_runtime_projection.test.mjs
node ops/verify_runtime_projection.mjs "$RUNTIME/rust/runtime-core" "$UI/flutter/tianxuan_flutter_ui" "$PREVIEW/tablet_app"
```

- 加载器只读取清单中的 15 个源文件并核对完整 Git blob，拒绝缺失、非普通文件、清单下的符号链接和版本漂移。采用只读的本地可信快照；这不是对并发篡改的隔离措施。UI-9 或后续版本若改变这些文件，应另行审计，不能直接替换基准。
- 固定布局识别器对照 7 个面板输入、3 个绑定输入和 5 个枚举的 25 个成员；用 17 条合成回执核对 16 条字段路径与全部状态、原因；逐项核对 #12 的 87 个请求、观测及相关类型成员，另对齐 19 个 Field 枚举与 Observed 字段名。
- 完整表共 175 行，含 19 个直接基线对照项和 1 个普通 UID 拒绝。检查键、唯一性、边界列及说明非空；**说明的语义来自逐项核读，不是程序自动证明**。通过只说明上述固定样本、源码和审计表吻合。
- 校验程序未运行 Flutter、Android、ADB 或外部命令；未建立真实设备通道。应用的可信身份绑定、当前项目权限、代次与旧回包处理、已选环境、交互 PTY 和授权撤回后的清理均须独立验证。
