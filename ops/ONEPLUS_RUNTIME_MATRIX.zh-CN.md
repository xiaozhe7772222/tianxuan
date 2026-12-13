# OnePlus 已授权开发平板：Linux 运行后端替换矩阵

基准：[v0.46.0，4fd6a503](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)。只读源码与发行 APK；没有启动进程、请求特权、安装应用或连接设备。以下「保留」「替换」「可选」是迁移决策，不是平板验收结果。

**可以沿用的是已经获准的普通单次命令分流点，不是整个旧 chroot 实现。** 只有 `LinuxRuntimeImpl.execute` 根据生效模式调用 `ChrootCommandBuilder`。启动、恢复、健康检查、交互终端和后台服务不是这条路径。先在 OnePlus 目标配置替换这些依赖，再决定该配置是否不打包 PRoot。不能只删库，更不能把普通应用权限、Shizuku、已选 ROOT 和已获准 ROOT 当成同一能力。

## 1. 如何核验

从仓库根目录，对独立、未改动的 v0.46.0 源码目录执行（Node 24，无 npm 依赖）：

```sh
node --test ops/verify_oneplus_runtime.test.mjs
node ops/verify_oneplus_runtime.mjs /path/to/clean-v0.46.0
node ops/verify_oneplus_runtime.mjs /path/to/clean-v0.46.0 --tsv
```

- 第一条是独立夹具与清单完整性测试；第二条重新计算并逐字节比对[源码行号索引](oneplus-runtime-v0.46.0.tsv)；第三条打印可复核的 TSV。不要直接对已经添加迁移文件的目录运行。脚本不联网、不执行 Git、Gradle、发行 APK 或原工程代码。
- 1,860 个文件（28,726,964 字节）均与该提交逐项 Git blob 相符。按 UTF-8 路径字节排序，将每项 `路径 + NUL + Git blob 十六进制 + LF` 拼接后 SHA-256 为 `47ea2748fe4bd38d4b439286f654d162ccf03f98e43611b438f3dcc9926ad211`。不含文件模式、空目录或仓库根的 .git；拒绝符号链接。除摘要校验外不分析 31 个含 NUL 的文件正文。
- 6 个接口的 52 个直接声明、25 个模型的 119 个构造字段按原顺序和行号核对。索引逐文件保留 Git blob；`backend_path_or_lines` 为路径或正文含 proot、chroot、link2symlink、.l2s 的命中；`runtime_lexical_lines` 为脚本列出的运行时类型、配置和调用关键词。两组分别为 184 和 103 个文件，合并契约后去重 260 个文件。命中包含注释、资料、资源、测试、相似字符串，不等于调用图。构造字段统计不含计算属性、方法局部变量、其他模块或序列化推断。
- 下面行号均相对基准；`L` 为 [LinuxRuntimeImpl.kt](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/LinuxRuntimeImpl.kt)，其他文件全路径及 blob 见索引。

## 2. 先分清权限与执行方式

| 入口 | 旧版事实 | OnePlus 边界 |
| --- | --- | --- |
| 模式选择与冷启动 | ExecutionMode.kt:6–58 定义 PROOT、SHIZUKU、ROOT；未知旧值回到 PROOT。SettingsDataStore.kt:202–203、319–357 分开保存 execution_mode、preferred_execution_mode；旧首选缺失时读有效值。TianXuanApplication.kt:102 发起恢复。 | 保留 id、shortLabel、title、summary、requiredPrivilege、capabilities 的显示/存储语义。展示文案不是硬件或权限证明。不要重写默认值为 ROOT。 |
| 权限状态 | PrivilegeManager.kt:27–134、176–217 区分 preferredMode、effectiveMode、availability、reason、shizukuAvailable、rootAvailable；CHECKING、ACTIVE、DEGRADED、UNAVAILABLE，另有 active/degraded 计算属性。冷启动先为最低权限，失败保留首选；切换中状态可保留前一次 effectiveMode。 | 每次需要授权的操作必须确认当前有效授权、范围及状态，而非只读设备标签或旧 effectiveMode。授权丢失时停止新的特权启动；若构建排除了 PRoot，则报告不可用，不伪报降级成功。其他配置保留旧兼容路径。 |
| DI 和责任边界 | runtime 的 di/runtime/KoinModule.kt:55–56、83–100、113–119、229–236、259–269、292–294 同时装配两个 builder，PrivilegeManager 为可选注入。健康检查和进程表仍各自依赖 PRoot。 | 分离授权状态、Linux 后端、PTY 所有者、生命周期；只把授权已确认的请求交给受限执行边界。保留原生 Android 操作各自审批，不将脚本、插件、MCP 或 Agent 自动提为宿主特权。 |

## 3. LinuxRuntime 的 29 个入口逐一归位

「沿用」限现有分流点；「替换」意味着必须先解除原有依赖；「保留」指保留可观察行为或数据，非原封不动移植实现。

| 接口成员 | 基准执行路径 | 目标与验收 |
| --- | --- | --- |
| state | L60–61、905–917 | 保留 NotInitialized / Initializing / Ready / Error；未验收不得报 Ready。 |
| activeDistroId | L63–64 | 保留当前发行版和默认 ubuntu，不与权限绑定。 |
| installedDistros | L66–67 | 保留列表状态与订阅。 |
| initialize | L265–358 | **替换** 289–295 的强制 PRoot 校验与后续健康探针；保留 ARM64、600 MiB 可用空间门槛、目录、旧 PTY 标记处理、OCI、配置、工作区、HostBridge、取消/错误状态。 |
| restoreInstalledState | L360–410 | **替换** 371–376 对 PRoot 文件的硬依赖和健康检查；保留已安装校验、选择回退、资源同步、桥接恢复。无授权不假装恢复成功。 |
| updateRootfs | L412–470 | **替换** 更新后探针；保留停止后台、用户数据、待确认更新与健康失败/取消/异常时回滚，检查活动交互会话和挂载已释放再切换文件树。 |
| checkRootfsUpdate | L472–488 | 保留 Ready 前提、发行版、AUTO 路由、版本/摘要和错误。 |
| healthCheck | L490–492；RuntimeHealthChecker.kt:13–111 | **替换** 安装检查与命令构建；保留发行版校验、os-release、架构、工作区写回和错误详情；新探针要区分本次写回和旧标记，不能把 PRoot loader 文案套在 chroot 上。 |
| switchActiveDistro | L102–115 | 保留安装校验、目录、选择持久化、列表刷新；已有会话继续绑定其发行版。 |
| installDistro | L117–137 | 保留 OCI、进度、配置、DNS、环境与刷新；此入口本身未先调用 ProotInstaller。 |
| importDistro | L139–191 | **替换** 155–159 强制安装器和导入后健康探针；保留本地归档、CPU、空间、配置、工作区、选择与取消。 |
| uninstallDistro | L193–222 | 保留最后一个系统保护、会话/服务关闭、桥接停启与更换活动系统；挂载未释放不得删除。 |
| resetSandbox | L224–263 | 保留目标选择、停止会话和服务、恢复配置与工作区；不能清理仍被引用的宿主数据。 |
| refreshInstalledDistros | L73–100 | 保留缓存失效、大小、安装时间、活跃状态、包管理器、显示文案。 |
| execute | L494–534 | **沿用已有分流点**，仅限已确认授权且输入语义已满足的普通单次命令。先补下表字段；不要把任意现有脚本直接交给特权上下文。 |
| startSession | L578–604、653–722 | **替换** 两份固定 PRoot 启动计划。保留 Native/Script 选择、标记清理、按发行版跟踪、失败不重复启动。 |
| buildInteractiveLaunch | L606–641、653–722 | **替换** 共用的 PRoot 计划。Termux JNI 是独立所有者；保留工作目录、argv、环境、历史和项目校验，不调用 NativePty。 |
| startBackground | L779–796；ProcessRegistry.kt:87–153 | **替换** 进程表内部固定 PRoot builder；保留 id、命令、工具、类型、发行版和挂载，重名先关旧会话，日志按 id/toolId 同步。 |
| stopBackground | L798；ProcessRegistry.kt:155–159 | 保留按 id 关闭、不存在返回 false。 |
| listBackground | L800；ProcessRegistry.kt:178 | 保留同步快照。 |
| cleanupDeadBackground | L802；ProcessRegistry.kt:169–176 | 保留失活筛选和数量；移除表项不能代替进程回收证明。 |
| observeBackgroundLogs | L804–805；ProcessRegistry.kt:73–85、180–181 | 保留按 id/toolId 订阅，每个键最多 500 条。 |
| getBackgroundLogs | L807–808；ProcessRegistry.kt:183–184 | 保留按键读取当前快照。 |
| clearBackgroundLogs | L810–812；ProcessRegistry.kt:186–188 | 保留按键清空不终止进程。 |
| shutdown | L814–820 | 保留交互关闭、后台停止、桥接停止、状态复位；外部 Termux 所有者须独立确认。 |
| withStorageCleanup | L822–835；StorageActivityGate.kt:4–24 | 保留安装互斥、活动计数、禁止并发启动与存活检查；覆盖外部 PTY 和挂载，不只检查已跟踪会话。 |
| rootfsPath | L869–870 | 保留按发行版解析。 |
| rootfsVersion | L872–873 | 保留版本可空。 |
| workspacePath | L875 | 保留共享工作区。 |

## 4. 命令字段不能随 PRoot 一起删

| ShellCommand 字段 | 旧版分歧 | 需要验证 |
| --- | --- | --- |
| commandLine | ChrootCommandBuilder.kt:68–78 用固定 bash 登录命令；ProotCommandBuilder.kt:65–74 采用 /bin/sh。RootfsValidator.kt:18–43 允许只有 sh 的镜像。 | 选择已验证可用的 shell，保留命令引用语义；不能假设每个发行版有 bash。 |
| workingDirectory | 默认 /root；PRoot 显式设置，现 chroot 未读取。 | 项目工作目录不能悄悄落到 /root。 |
| environment | PRoot 由 EnvironmentResolver.kt:5–48 依次合并基础值、manifest、provider，当前调用传 provider；旧 chroot 设置固定 HOME、PATH、TERM、LANG，未读取调用方字段。 | 保留必要的客户端与构建环境，隔离宿主/来宾变量，不透传密钥。PATH 中的用户和工具入口、TMPDIR、桥接 URL/端口、Android 路径提示、交互 TERM 与非交互 DEBIAN_FRONTEND、CI、NONINTERACTIVE 逐项审查。LinuxEnvironmentManager.kt:18–23、132–169 的用户变量来自发行版 profile。 |
| timeoutMs | 默认 30,000 ms；L528–533 转交执行器。 | 区分命令超时和上游取消，不能只终止外层包装进程。 |
| onOutput | L528–533 转交执行器，两路并发排水。 | 逐流保留限额、回调失败隔离、截断及终止日志，不能因回调阻断排水。 |
| useQemuCompatibility | 默认 false；L536–561 先验证偏好及独立 x86_64 guest，返回 rootfsDir、emulatorBinary、optDir。仅 PRoot builder 接收 emulatorBinary。 | 不能把 QEMU 请求当 ARM64 普通命令。未验证独立后端前显式报告不支持或保留有能力的兼容配置。 |
| forcePty | 默认 false；ProotCommandBuilder.kt:73、158–166 作构建输出适配，旧 chroot 未读取。 | 验证长构建实时日志与无 PTY 情况，不能静默丢弃请求。 |

- **隐式宿主依赖**：L530 即使传空环境，ProcessShellExecutor.kt:27–37 仍先加入 RuntimePathManager.hostProcessEnvironment()。RuntimePathManager.kt:209–247 会准备库与临时路径；有发行版参数时还会处理旧 QEMU 文件，有 rootfs 时创建 .l2s。分离宿主准备、来宾配置、数据迁移，不在普通查询中修改用户数据。
- ShellExecutor.execute 的五个参数为 command、workingDirectory、environment、timeoutMs、onOutput。ProcessShellExecutor.kt:39–116、124–195 关闭 stdin，并行排水，单流 2 MiB/块 16 KiB、连续 8 次回调失败停用、正常排水宽限 5 秒、超时处理各 1 秒。保留 CommandResult 的 exitCode、stdout、stderr、durationMs、timedOut、aborted，成功要求退出码 0 且两标志均否。旧实现超时设 124，调用方取消会重抛而非直接返回 aborted=true；正常排水超时返回空串，不可误读注释为已保存部分输出。
- **挂载**：L724–751、StorageMountBinding.kt:9–68、StorageMountBindingEntity.kt:12–48。模型和持久化各有 id、name、hostPath、guestPath、enabled、isSystemDefault；保留自定义开关、系统默认不可删、共享目录规范化边界和 guest 允许根 /mnt、/sdcard。SettingsDataStore.kt:929–945 共享存储默认关，下载、文档默认开；开启整根共享时不另加两个子项。已有 chroot 构造器与 PRoot 对目录可读性、规范化和错误处理并不等价。必须拒绝越权路径，确认选定绑定实际生效，不能依赖忽略错误的挂载脚本；未证明独立隔离、可回滚、并发引用计数和最终卸载前，不把旧实现视为安全沙箱。
- **平板分屏**：TerminalWorkspace.kt:17–100 校验登记唯一性、路径、符号链接、取消关联与导入标记；非 /root 还解析实际 argv 的 -w 和 -b 并核对父绑定与嵌套覆盖。TerminalSessionManager.kt:68–74 构建后、启动前调用它。新后端必须以已验证的结构化工作目录和挂载计划完成等价检查，不能简单移除旧断言。

## 5. PTY、持久化和进程管理不等于 PRoot

| 契约 | 需保留或重构 |
| --- | --- |
| SessionConfig；PreparedInteractive | LinuxSession.kt:16–25 的 columns=80、rows=24、workingDirectory=/root、environment 为空、commandLine 默认交互 bash；allowSttyResize 默认只对两种交互 shell 为真，showBanner 默认 false。L643–722 保留 distroId、effectiveConfig、command、fallbackCommand、hostEnvironment、markerFile、markerPath 的职责；检查 sh 回退、补充组差异和可选横幅。 |
| PtyManager；LinuxSession | nativeAvailable、open、openNative 不决定来宾后端。pid 可空、isAlive、output、write、resize、interrupt、close 都保留；TerminalOutput 的 stream（STDOUT/STDERR/SYSTEM）、text 不变。NativePtySession.kt:37–178 原生读 8192 字节，通道 1024 项，ETX 中断，缩放 20–400 列、5–200 行；关闭时 500 ms 宽限及 1,000 ms 读任务等待，不把超时当作安全释放。 |
| 兼容会话 | ProcessLinuxSession.kt:34–117 合并 stderr，UTF-8 字符流一次 4096 个字符，队列 1024，pid=null，写入后 flush；缩放优先回调，允许时才可使用输入路径。L753–777 外部缩放回调仍固定经 PRoot，超时 2 秒，必须替换。关闭宽限 500 ms。MCP 不能被输入命令或横幅污染。 |
| 外部终端 | InteractiveLaunchSpec 的 executable、arguments（含 argv[0]）、workingDirectory、environment（KEY=VALUE）；L606–641 的 HOME、PATH、HISTFILE、HISTSIZE、HISTFILESIZE、HISTCONTROL、PROMPT_COMMAND 语义单独验证，不照搬全量宿主环境。TerminalProcess.kt:9–39 的 session、isAlive、finish、write 属 Termux，未布局 pid≤0 不发送终止，已运行关闭最多等待 5 秒。 |
| 终端记录 | TerminalSessionEntity.kt:12–44 的 id、label、workingDirectory、createdAt、sortOrder、distributionId（默认 ubuntu）是配置而非进程或输出快照。TerminalSessionManager.kt:28–39、103–126 保留句柄 id、label、workingDirectory、distributionId、process 与恢复失败 id、label、message。恢复不改旧记录，不替换失败项目。 |
| 后台管理 | ProcessRegistry.kt:19–51、87–189 定义 start、stop、stopAll、cleanupDeadProcesses、list、observeLogs、getLogs、clearLogs。ManagedProcess：id、startedAt、session、toolId、pid、type。TERMINAL/SERVICE/COMMAND/UNKNOWN 有区别；start 默认 SERVICE，模型默认 UNKNOWN。注册表变更串行、列表加锁，收尾要核对进程身份、子进程和描述符归属。 |

**独立产物证据**：[PTY 名称检查](VERIFY_PTY_JNI.md) 的旧 APK 7 个 DEX 声明与 7 个旧包名导出按预期短名匹配 0/7；[原生门禁](VERIFY_NATIVE_APK.md) 中 libtermux.so 的两个 PT_LOAD 为 4 KiB。两者均不能由去掉 PRoot 修复，也不等于已观察到设备崩溃。若 Rust 替换后不再提供旧 JNI 契约，应为真实新边界建立检查，不应随意保留无用旧库。

## 6. 发行版数据与迁移条件

- RuntimeInstallRequest：distributionId、registryRoute（AUTO/OFFICIAL/CHINA_ACCELERATED）。DistributionSpec：id、displayName、version、imageReference；目录内十项 ubuntu、debian、kali、arch、fedora、alpine、almalinux、rocky、opensuse、manjaro。RootfsUpdateInfo：distroId、imageReference、currentVersion、currentDigest、latestDigest、hasUpdate。见 RuntimeInstallRequest.kt:3–46。模型存在不等于每个镜像已真机可用。
- RuntimeState.Initializing：step、progress、detail、transfer；Error：throwable。DownloadProgress：downloadedBytes、totalBytes、phase。DistributionTransfer：distribution、phase、downloadedBytes、totalBytes。保留 CONNECTING/DOWNLOADING/EXTRACTING，未知总量不编造百分比。InstalledDistro：id、displayName、sizeBytes、installedAt、isActive、packageManager、statusText。
- RootfsValidation：bashPath、posixShellPath、interpreterPath（bashPath 可指向选中的 sh）；保留 ARM64、解释器、镜像内符号链接校验。RuntimeHealth：status、osRelease、architecture、workspaceWritable、detail，故障原因按实际后端给出。不能混淆 guest ELF 解释器和 PRoot 外置 loader。
- RuntimePathManager.kt:17–68、76–157、166–201：按发行版保留 rootfs、home、opt/tianxuan 下的 runtimes、tools、scripts、data、bin、元数据、安装和更新标记、版本摘要、分层记录、staging、previous；共享 workspace、attachments，兼容旧附件、缓存、临时目录与日志。切换后检查既有项目可读写、应用仍有权访问新文件、版本回退不丢历史。
- 保留 selected_distribution、qemu_compatibility_enabled、mount_download_enabled、mount_documents_enabled、mount_shared_storage_enabled、execution_mode、preferred_execution_mode 的兼容读取。配置、数据库实体和显示状态不能当成本次设备能力证明。

## 7. 工作流闭环与可选移除清单

| 工作流或组件 | 源码证据 | 允许移除前的条件 |
| --- | --- | --- |
| 开箱、更新、重置 | OnboardingViewModel.kt:193、220、237；DeveloperViewModel.kt:258、282、305、333、395；SettingsViewModel.kt:329、355、385、406；HomeViewModel.kt:305、323；ChatViewModel.kt:193 | 新装、手动导入、升级旧数据、恢复、切换、更新失败回滚、目标重置/卸载分别验证；未授权暂停，不吞错误。 |
| 工具与 MCP | ToolManager.kt:868–878、LinuxMcpStdioChannel.kt:24–53、67–130 | 交互工具传递项目目录；MCP 保留启动等待、环境脱敏、禁止交互缩放注入、逐行帧限制与通道取消。不得扩大第三方脚本权限。 |
| Agent、工作流、服务 | ToolExecutor.kt:1268–1364；BuiltinNodeExecutors.kt:88–115；GenericRecipeInstaller.kt:231；LocalLlmManager.kt:220；SshServiceManager.kt:260；LocalServiceLauncher.kt:87–116 | 分别验证普通命令和托管后台的启动、日志、取消、退出、死进程清理与服务停止。FtpServiceManager.kt:148–157 使用 rootfs/工作区路径，不能仅凭服务名称归入同一启动方式。 |
| 构建、跨架构 | WorkspaceBuildRunner.kt:414–425、481–486、549–554、643–654、693–698、720–725；WorkshopSettingsViewModel.kt:425；QemuCompatibilityLayout.kt:6–29；tianxuan-build.sh:273 | ARM64 构建、日志、取消与 x86_64 兼容请求分开验收。后者依赖独立插件目录、可执行模拟器、guest shell 和动态加载器；只做 ARM64 不代表已有兼容请求可静默改变行为。 |
| 生命周期与宿主权限 | RuntimeLifecycleSupervisor.kt:47–180；HostActionNodeExecutor.kt:183、467；GuiAccessibilityEnabler.kt:30；VirtualDisplayCoordinator.kt:91 | 保留应用级租约、前台服务和各自的授权检查。只有具备并获准的宿主能力才可显示为可用。 |
| 提示词、技能、设置与诊断 | PromptRouter.kt:19、30；SystemPromptBuilder.kt:235–270；PrivilegeSectionRenderer.kt:29–30；SkillCompatibilityEvaluator.kt:25–29；HomeViewModel.kt:58、284；EnvironmentDoctor.kt:32、171–184 | 把提示、技能兼容、日志与 UI 按真实后端分流，旧 ID/搜索别名保留兼容。不要让 chroot 模式继续被提示为无权限的用户态模拟环境，也不能承诺未经验证的硬件能力。 |
| 专用启动器 | ProotInstaller.kt:26–93；ProotCommandBuilder.kt:23–73、76–156、182–250；RuntimePathManager.kt:159–165、203–247、262–279 | 仅 OnePlus 配置可考虑排除 tracer、loader、PRoot 参数与版本检查、PROOT_LOADER、PROOT_LOADER_32、PROOT_TMP_DIR、PROOT_L2S_DIR。先替换存活性、退出清理、工作目录、输出、挂载与兼容语义，不能移除共享目录或所有临时变量。 |
| 旧磁盘、包管理策略 | ProotMountLayout.kt:7–33；StorageManager.kt:118–123、213；DistroConfigurator.kt:34–74、303–330；DevEnvironmentSuite.kt:199 | .l2s 可能承载旧硬链接内容，绝非普通缓存。先验证迁移、备份和回退，再决定专用映射是否退役；保留受限占位符识别，不能批量删除或放宽权限。区分包管理适配、通用 DNS/资源同步和安全策略，不能按包名整段移除。 |
| 包装与依赖 | app/build.gradle.kts:194–210、305–355；tools/prepare-proot-runtime.ps1；RuntimePathManager.kt:69–72 | preBuild 对 libproot.so、libproot-loader.so 有硬校验，删库前必须按构建配置改门禁。不能整体关闭原生检查，ARM64、剩余库、独立 PTY、RTK 和签名仍需各自验证。 |

**发行 APK 证据**：对 SHA-256 `c1a788a4bf3aff927735b262172765fbfa095c6d932739900baf3c790b073061` 执行 `node ops/verify_native_apk.mjs --json TianXuan-v0.46.0-arm64.apk`，已知对齐差异会退出 1。十个打包的 ARM64 ELF 中，只有 libproot.so 的 DT_NEEDED 同时包含 libtalloc.so.2 和 libandroid-shmem.so；后者两项未在其他九项的 DT_NEEDED 中出现。源码树里的 libtalloc.so 的 SONAME 为 libtalloc.so.2。故这两项仅列为**随 tracer 一起复核的候选**，不是已证明可删；仍须查动态装载、资源同步、运行时副本和最终 APK。

**放行条件**：云端为新 OnePlus 配置产出可复核 APK，记录提交、摘要、签名、ABI、依赖和真实新桥接契约。设备验证须另行获准，按本表核对授权有效/拒绝/撤销、冷启动与升级、分屏项目、目录一致性、MCP、后台与长构建、取消、并发、挂载释放、回退及权限边界。此检查点不改变任何产品分支选择、不移除文件，也不声称已完成 Rust 运行时或设备验收。
