# 运行环境：权限、后端和工作区的证据边界

基线为 [v0.46.0 / 4fd6a50](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)。UI-7 提供独立的只读 Flutter 部件，UI-8 将它接到 IDE 顶栏。没有替换 Android 引导、设置或宿主，没有检查任何设备。下文的“保留、改写、隐藏”是接入时的规则，不代表原页面已完成迁移。

## 接入方式与不能推断的结果

在有宽度约束、可纵向滚动的宿主内放置 `RuntimeCapabilitiesPanel(evidence: snapshot)`。可空的 `snapshot` 是可信宿主按当前应用、当前项目和同一轮检测提供的 `RuntimeEvidence`。不传参时只提示尚未收到宿主检测结果。不得为填满界面而默认 Root、默认 PRoot 或读设备型号猜测结果。

| 输入 | 显示条件与失败语义 |
| --- | --- |
| preferredPrivilege | 仅表示首选的普通应用、Shizuku 或 Root。不能用它确认现有授权。 |
| effectivePrivilege、privilegeStatus | 检测中、不可用、失败与未检测分别展示。只有宿主报告生效或降级，且明确给出生效权限时才显示该权限；若为 Root / Shizuku，还须相应的应用授权检测通过。降级只展示宿主返回的实际权限，不自动选择其他权限或引擎。 |
| reportedBackend | 显式报告 chroot 或 PRoot，且对应环境检测通过才显示当前后端。找到某个环境不等于选中它；有 Root 不代表 chroot 可用。手动 SSH 不属于此处的执行后端。 |
| checks | 只读复制七个独立维度：本应用 Root 授权、本应用 Shizuku 授权、chroot、PRoot、当前项目读、当前项目写、PTY。每项独立支持未检测、检测中、通过、未获授权、不可用、检测失败、已过期。缺省是未检测，不把失败当否决，也不把能读当能写。 |
| observedAt、expired | 仅显示宿主给出的记录时间（UTC）；不编造时间或自动推算有效期。宿主标为整轮过期时清除生效权限和后端的正向展示；已测各项显示过期，未测仍是未检测。单项过期也不能确认对应的权限或后端。 |

该部件没有探测、命令、授权申请、安装、下载、切换、挂载、写入、系统设置或导航回调，不接收原始日志和异常原因。宿主须拒绝过时回包，在切项目、重启、权限改变或结果失效时置空或传入新快照。显示值不是操作凭证；每次读取、写入及终端操作仍由宿主独立检查。若没有可靠的项目写入证据，该项应留空，不为展示状态自动试写。

## IDE 顶栏接入（UI-8）

点搜索旁的运行环境图标查看报告。窄窗保留 48dp 入口，宽度允许时补充标题。图标、提示文本与读屏标签同时传达状态；首选权限和生效权限分列。标题最多显示已确认的后端名，不会把后端名当作“项目就绪”。当宿主没有接入时仍可查看说明，默认无刷新、授权、安装或切换按钮。

宿主在每个工作区的状态容器中创建一次绑定和数据源，传给同一控制器的工作台。最小接入不提供任何回调：

```dart
final reports = ValueNotifier<RuntimeEvidence?>(null);
final status = IdeRuntimeStatus(owner: controller, evidence: reports);
final shell = IdeShell(controller: controller, runtime: status);
```

- 只将可信宿主为**该项目**返回的新快照赋给 `reports.value`。清空时赋 null；无证据不发假成功，不预填 Root 或 PRoot。组件按控制器对象身份核对，不同控制器即使同名也不接受对方的数据。替换控制器或有效绑定时关闭旧检查窗口、解除旧监听；不弹出更上层的页面。不要在每次 build 重建绑定。工作台解绑后由宿主释放它创建的数据源。
- 可选的 `requestRefresh` 是无参的 `Future<void> Function()`，只允许请求只读状态更新。只有明确注入且用户主动点刷新才调用；打开、旋转、重新打开或切换面板不调用。宿主检测中或请求尚未结束时禁用重复请求。关闭再打开不会绕过限制。关闭不代表取消宿主任务，宿主仍负责过期请求、超时及回包顺序。
- 回调返回不代表检测通过。没有不同的快照时提示“尚未收到新报告”，重复通知同一对象不当作新报告；请求抛错只提示“无法请求更新”，不回显异常。旧报告若保留，会标注仍是上次报告。先收到新的宿主快照、后收到旧请求的异常时，不用该异常盖掉新结果。旧绑定的迟到通知不能改变新工作区。
- Esc、关闭按钮或导航器收到的返回先退出检查窗口，不清空草稿、不消费浏览器历史、不触发工作台退出。小窗可滚动，刷新时回到报告开头，以免状态提示被遮挡。没有实际设备证据时不能据此认定系统按键、IME 或 TalkBack 验收通过。

## 旧版入口与状态转移

源码位置：各模块 `src/main/java/top/wkbin/tianxuan` 下，feature 屏幕在 `ui/<模块>`；下表用文件名和行号定位。

| 证据 | 旧版实际转移 | 已有运行环境时的接入规则 |
| --- | --- | --- |
| app/MainActivity.kt:142–150、315–319；OnboardingViewModel.kt:47–57 | 启动只等偏好加载。已完成引导者进入主界面，后台恢复 Linux 不阻塞启动。 | 保留完成标记与运行就绪状态的区别。未收结果不等于安装失败。 |
| OnboardingScreen.kt:94–120、126–219；OnboardingViewModel.kt:187–247 | 首次显示系统设置；安装、导入或恢复成功，且 RuntimeState.Ready 后进入模型页。安装与导入互斥，失败可重试或复查。 | 这是新用户被旧环境准备流程阻挡的位置。已有后端的产品不应强制重新安装 PRoot。工作区文件、终端、模型各看独立证据，不能只改标题便当作已接入。 |
| OnboardingScreen.kt:97–100、222 起；OnboardingViewModel.kt:303–357 | 页面分支是系统设置和模型设置；跳过模型或保存成功才标记完成，模型保存失败时留在页面并提示错误。 | 模型导入、选择、稍后配置与 Linux 后端分开，不因 Root 而改写模型配置或自动提交。 |
| navigation/GuestTerminalActivity.kt:16–36 | 手动访客 Activity 使用独立入口和安全窗口；引导和独立终端都可显式进入。 | 保留手动连接边界，不自动复用到 Agent、工作区、普通 PTY 或文件授权。 |
| core/model 的 ExecutionMode.kt、PrivilegeCheckResult.kt；runtime/privilege/PrivilegeManager.kt:27–105 | 旧模式把 PROOT、SHIZUKU、ROOT 放在同一枚举。冷启动先限制特权，检查首选；未能恢复时保留首选、实际降级。Authorized、Unauthorized 和 ServiceNotRunning 不等价。 | 将 Android 权限与 Linux 引擎分开。旧 PROOT 默认值不能证明环境安装成功；旧枚举中关于性能、容器或加速器的文字不是检测证据。 |
| SettingsViewModel.kt:614–636；LinuxEnvironmentSettingsScreen.kt:61–84、207–284 | 原弹窗点选会主动调用切换和授权；页面分别读取首选与生效模式。 | 只读部件不接原授权弹窗，也不触发模式切换。 |
| HomeViewModel.kt:35–39、58、128–144、284；HomeScreen.kt:983–1000、1121 | 模式徽章订阅权限状态，但引擎版本曾写死为 proot-distro 5.9.0。 | 权限状态、后端名称、已验证版本分开，无版本证据时省略。 |

## 默认语言与英语资源逐项矩阵

下面是 feature 的 home、onboarding、settings 三模块中，默认语言与英语两个资源目录内，**字符串正文**匹配 root、shizuku 或 droidspaces（不分大小写，含 PRoot、chroot、RootFS）的全部条目。路径缩写为模块名/资源文件:行号；本版本两种语言的匹配行号一致。资源存在不代表控件当前可达。

| 资源名 | 文件与行号 | 对应旧义与迁移处理 |
| --- | --- | --- |
| onboarding_description | onboarding/strings.xml:4 | 内建工作区要求独立 PRoot；改为分别展示可用工作区与后端，不设统一安装门槛。 |
| onboarding_guest | onboarding/strings.xml:15 | 手动直连 DroidSpaces，不导入；不等于当前工作区已就绪。 |
| onboarding_import | onboarding/strings.xml:16 | 旧环境有独立 RootFS 导入；无该能力时不放入口。 |
| onboarding_import_hint | onboarding/strings.xml:17 | 旧流程只导入独立副本，不接原容器；不能把已有 chroot 当作待导入压缩包。 |
| home_mode_proot | home/strings.xml:31 | 免 Root 是旧模式说明，不能作为当前后端证据。 |
| home_mode_shizuku | home/strings.xml:32 | 需要服务授权；服务缺失和授权失败分开。 |
| home_mode_root | home/strings.xml:33 | 设备有 Root 不等于授予本应用。 |
| settings_legacy_0072 | settings/legacy_strings.xml:73 | LinuxEnvironmentSettingsScreen.kt:153，旧 PRoot 存储映射，不套用到 chroot。 |
| settings_legacy_0074 | settings/legacy_strings.xml:75 | LinuxEnvironmentSettingsScreen.kt:213，三模式摘要拆成权限与后端。 |
| settings_legacy_0094 | settings/legacy_strings.xml:95 | SystemDevSettingsScreen.kt:463，改变系统限制的操作须另行授权，本部件不提供。 |
| settings_legacy_0103 | settings/legacy_strings.xml:104 | SystemDevSettingsScreen.kt:229，进程追踪只标实际支持的引擎。 |
| settings_text_0007 | settings/legacy_strings.xml:155 | SettingsLocalization.kt:175，旧 PRoot 品牌描述；不当作实时能力。 |
| settings_text_0008 | settings/legacy_strings.xml:156 | SettingsLocalization.kt:176，另一处旧品牌描述；不作为可达屏幕证明。 |
| settings_text_0018 | settings/legacy_strings.xml:166 | StorageMountSettingsScreen.kt:82，旧映射参数只属于相应引擎，不照抄为通用挂载。 |
| settings_text_0075 | settings/legacy_strings.xml:221 | ToolDetailScreen.kt:184，修复说明须对应实际运行环境及审批，不能自动调用代理。 |
| settings_text_0078 | settings/legacy_strings.xml:224 | SettingsScreen.kt:190，保留系统保活与诊断概念，取消固定 PRoot 控制台表述。 |
| settings_text_0224 | settings/legacy_strings.xml:367 | DistroManagementScreen.kt:566，RootFS 进度只用于真实安装任务。 |
| settings_long_002 | settings/legacy_strings.xml:493 | ToolSelfHealingHelper.kt:24，旧修复提示词预设 PRoot；不能作为 chroot 诊断依据。 |
| settings_long_004 | settings/legacy_strings.xml:495 | SystemDevSettingsScreen.kt:447，保留后台进程限制的解释，不假定已解除。 |
| settings_long_005 | settings/legacy_strings.xml:496 | McpSettingsScreen.kt:161，本地 Stdio 需要执行后端，SSE 是另一条连接链路。 |
| settings_long_014 | settings/legacy_strings.xml:504 | SettingsLocalization.kt:521，旧 chroot-less 架构标签不是对当前设备的判定。 |

配套的 `onboarding_distribution`、`onboarding_mirror*`、`onboarding_initialize`、`onboarding_retry`、`onboarding_preparing`、`onboarding_recheck`（onboarding/strings.xml:5–14）随旧安装或复查流程呈现，不随设备是否有 Root 决定。引导的模型页另见同文件 18–27 行。

## 搜索入口与实际路由

来源为 SettingsSearchRegistry.kt 各项及 TianXuanNavHost.kt:370–473。以下 7 项是 82 个注册项中命中同一组关键词的完整集合，包含仅关键词命中的项目。搜索 ID 不能直接当作路由或授权。

| 搜索 ID | SettingsSearchTarget | 实际注册目标 | 行号与处理 |
| --- | --- | --- | --- |
| agent_cmd_timeout | AGENT_EXECUTION | AgentSettingsDestination | 243，前台命令超时可保留，去掉固定的 PRoot 前缀。 |
| linux_distro | DISTRO_MANAGEMENT | DistroManagementDestination | 330，发行版管理依后端能力提供。 |
| linux_distro_custom_tar | DISTRO_MANAGEMENT | DistroManagementDestination | 376、381，归档导入不是复用原容器，两项到同一个管理页。 |
| linux_storage_mounts | STORAGE_MOUNTS | StorageMountSettingsDestination | 408，存储共享与 PRoot 参数分开。 |
| linux_privilege_mode | PRIVILEGE_MODE | LinuxEnvSettingsDestination | 528、532，原目标是 Linux 设置页而非直接触发授权。 |
| system_developer | DEVELOPER_OPTIONS | DeveloperDestination | 665，按可用来源展示诊断，不限定 PRoot。 |
| system_adb_logcat | ADB_LOGCAT | AdbLogcatDestination | 675，免 Root 的独立日志通路不应因设备已 Root 而移除。 |

## 资源表之外，需按语义保留的入口

- TianXuanNavHost.kt:500–515 保留存储用量、应用管理、环境变量、SSH、FTP 与发行版管理的不同目标。SshSettingsScreen.kt:118、180–195、227、372 和 FtpSettingsScreen.kt:472–479 的 root 是 Linux 登录账户；Terminal 的 strings.xml:26 中 /root 是目录。它们都不是 Android 授权。AppManagementScreen.kt:76 区分应用列表与有特权的管理操作。
- SettingsScreen.kt:190、SystemDevSettingsScreen.kt:248、permission/PermissionGuideData.kt:77、141、172 和 PermissionGuideScreen.kt:168 的后台维护或兼容插件不是 Root 检测。AboutCommunityScreen.kt:190 与 AppearanceSettingsScreen.kt:485 的固定 PRoot 文案分别是介绍和显示样例，不能代替状态。TerminalScreen.kt:204 和 terminal/strings.xml:36 也须按实际引擎显示。
- developer/strings.xml:20–21、41–42、70–71 中的准备、重置和更新只适用于其实际管理的环境；不对既有容器复用。workspace/strings.xml:99 中无需 Root 的 APK 来源功能是独立文件操作。chat/strings.xml:88–89 的审批语义也不因有 Root 而失效。

## 可复验范围

`dart tool/check_runtime_labels.dart /path/to/v0.46.0` 对照 [固定 Git blob 清单](runtime-labels.lock.tsv) 中的 16 个 XML 文件及 2 个 Kotlin 文件，从原始格式复核上述 21 个双语资源和 7 个搜索目标。可选第二个参数为同版资源镜像的根目录。需要本地 Git 和完整源码，不联网，不由应用调用。该校验限于列出的目录、语言和关键词；其余源码状态及硬编码控件是逐处核读的结论，并非自动校验结果。

`flutter test --no-pub test/runtime_capabilities_test.dart` 覆盖未接入、证据冲突、降级、过期、更新、无点击语义、局部宽度和字体放大。所有结果为合成夹具；不是实际权限、运行环境、APK 或设备验收记录。

`flutter test --no-pub test/runtime_status_test.dart` 覆盖顶栏入口、只读默认值、实时替换、显式刷新、重复请求、异常脱敏、同名项目隔离、叠加导航、编辑和浏览器返回、320–1280dp 布局、模拟键盘与字号放大。没有注入真实宿主探测器或设备权限。
