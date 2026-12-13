# 注册 chroot 只读元数据探测

能力标识：`read_registered_os_release_id`。**supported 只表示这次从已登记的目录与文件对象中，读到了唯一、格式有效且与登记一致的发行版 ID。** 它不证明能够进入 chroot，不证明 Root 权限、架构、工作区读写、构建、PTY、后台、桥接、挂载、网络或整体健康。其余能力均未探测，不得解释为「已支持」或「不可用」。

## 对应 v0.46.0 的一条真实入口

基准：[4fd6a503b33ec1888824957bfdbbd71735716024](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)。仅拆出开发者「运行健康检查」中的**发行版元数据**一项，新模块没有接管完整检查或旧 UI。

| 基准位置 | Git blob | 对照 |
| --- | --- | --- |
| feature/developer 的 DeveloperScreen.kt:163、169–190 | 2b7da4cb5a489eb44ffe491a7c1348c594a9d800 | UI 表格分开显示系统、架构、工作区可写。新版只读结果应另列「已注册系统标识」，不能把未知可写性显示为否。 |
| 同模块 DeveloperViewModel.kt:62–63、328–340 | 638571c1f5a244fa771fcee8d4b8ab01b44e383a | 点击后防重入、置忙、调用 healthCheck、显示结果或错误、复位。探测失败必须覆盖旧成功结果。 |
| runtime 的 LinuxRuntime.kt:25 | d4e1167b798283b0c1ba336bfa16b5a3667e43ee | healthCheck(distroId?) 返回 RuntimeHealth；新报告是单独类型，不直接填充原对象。 |
| LinuxRuntimeImpl.kt:490–492 | 49b6732901a9c15db49c785926ac472d7d79ac44 | 旧调用省略目标时选当前发行版；新边界要求宿主事先明确登记，拒绝隐式选择另一系统。 |
| RuntimeHealthChecker.kt:13–61、92–103 | 802fec4e1942be11ee2d7470ed904336112e4c1a | 原探针先要求 PRoot 和已安装发行版，执行命令收集系统说明、架构及工作区写入标记。此处只读前者的 ID 子项，不运行命令、写标记或读旧标记。 |
| RuntimeHealth.kt:3–16 | c7158cc9fb8af7433a85f06ba7d320c2247d303e | 不合成 HEALTHY/UNHEALTHY、osRelease 全文、architecture、workspaceWritable、detail，也不改 RuntimeState.Ready。 |
| rootfs/RootfsValidator.kt:11–43 | cec8ea20c99d63b5f55702356225cebbff2e5b5c | 原校验允许 etc/os-release 或 usr/lib/os-release。宿主须明确授权其中一个来源；本检查不验证 shell、ELF 或解释器。 |
| privilege/PrivilegeManager.kt:27–134、176–217 | ef580636e89164163d75f5003a14180769c6b275 | 首选、实际模式和授权状态分离；不从设备已 Root、旧设置或界面传入的布尔值推导读取权限。 |
| app 的 RuntimeHealthCheckerTest.kt:28–78 | 79644bc4d2d3ef3e2eeea14355505a85781ebe78 | 原回归测试使用两套安装及假执行器，确保不改查另一发行版。新测试用两个只读合成目录，既验证各自成功，也验证交换目录或文件时拒绝，缺失时不回退。 |

## 输入与信任边界

1. 可信宿主从用户已授权的**单一登记**取出 Registration。label 为非路径登记标签，distro_id 为规范化的天玄发行版 ID，expected_os_id 为明确登记的来宾 ID。二者可能不同，不自动猜别名。标签、发行版 ID、来宾 ID 分别限 64、32、64 字节，首位限小写 ASCII 字母或数字，其后允许小写字母、数字、下划线、短横线；仅来宾 ID 另允许点。
2. rootfs 和 release 各用文件系统设备号 device 与非零 inode 绑定；二者不得是同一对象。ReleaseSource 只有 Etc 与 UsrLib。宿主必须已验证同一来宾内的实际归属、可信来源和规范位置，并在登记有效期内保持对应句柄存活。这里仅校验两个已登记对象与来宾 ID，**不能凭两个 inode 证明目录包含关系、镜像完整性或挂载命名空间**。对象号不是跨重启的永久标识。
3. `probe(registration, authority, handles)` 由可信宿主串行驱动。authority 只读当前状态，不发起授权；只有相同登记且授权有效时才返回 RegisteredChrootRead，并提供非零 epoch。授权或登记变化须更换 epoch，且不能复用。获取句柄前、读取前、出结果前均重新核对；变化时压过任何成功结果。宿主负责权限与对象有效期的一致性，三次检查不是原子安全边界。
4. handles 借出已批准、已经打开的目录与唯一普通文件的只读 File 引用；不能让脚本、Flutter 表单或任意消息指定路径、FD 数字、凭据或 argv。探测函数不打开路径，不查找其他应用，不收集文件列表，不进入来宾，不申请权限。宿主没有可用的授权句柄时直接报告缺失或拒绝，不能改走搜索。
5. Unix/Android 适配只核对元数据与链接状态、做一次至多 8192 字节的定位读，不改变共享文件游标；对比读取前后的对象身份、长度、mtime 和 ctime。短读、对象变更或权限变化不返回成功。输出不含文件正文、原始错误或宿主路径。此上限针对数据与调用次数，不是对宿主回调或文件系统阻塞时间的承诺。
6. ID 解析只接受 UTF-8、无 NUL、唯一的明文或成对单/双引号赋值；不求值、不展开变量、不用 ID_LIKE 替代。只解析这个受限字段，不宣称验证整个 os-release 文法。

## 结果约定

| status() | 明确原因 | 对外含义 |
| --- | --- | --- |
| supported | Registration 完整匹配 | verified_backend() 返回 `registered_chroot`，代表已登记来源类型，不代表实际执行后端已启动。保留登记标识、发行版、来宾 ID、两个对象身份及来源供可信宿主核对；UI 不需公开内核对象号。 |
| missing | Registration / DirectoryHandle / ReleaseHandle / ReleaseId | 无登记、无指定句柄或缺少唯一 ID 所需数据；不另选系统。 |
| denied | NotAuthorized / WrongBackend / DifferentRegistration / AuthorizationChanged | 授权无效、模式不符、不是同一登记或检查中状态变化。 |
| denied | WrongDirectory / WrongReleaseFile / MetadataUnavailable / Oversized / Unreadable / ChangedDuringRead / MalformedRelease / UnexpectedReleaseId | 当前只读检查未通过，按原因区分身份、读取和数据问题；不是对设备权限状态的统一断言。 |

missing 和 denied 均不返回已验证后端或对象身份。这里没有 FFI 导出、应用登记服务、权限弹窗或设备探测回执，不能把合成测试当真机数据。

## 本地复现

```sh
cargo fmt --check
cargo test --locked --offline
cargo test --locked --offline --release
cargo clippy --locked --offline --all-targets -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --locked --offline --no-deps
cargo build --locked --offline --release --target aarch64-linux-android
```

独立夹具位于 tests/fixtures/chroot 与 tests/fixtures/chroot-alpine，仅含不带真实设备数据的 os-release 文本。文件句柄测试在 Unix 主机执行；Android 交叉构建仅检查 Rust 库，不能代替平板运行。

## 独立 JSON 回执（v1）

`Report::receipt_json()` 只编码前述单一读取结果。紧凑 UTF-8 单行，不含换行符，最大 640 字节。它没有设备签名、时间、来源证明或授权票据，也不提供解析后直接执行的入口。**格式正确不等于内容属实**；可信宿主需要单独校验登记来源、有效期和授权状态，不得以回执申请或恢复执行权限。

| 固定顶层字段 | 约定 |
| --- | --- |
| schema | tianxuan.registered_chroot_read.v1 |
| capability | read_registered_os_release_id |
| status | supported、missing、denied 之一 |
| verifiedBackend | 仅 supported 为 registered_chroot，否则为 null。是登记的来源类型，不是已进入的上下文。 |
| identity | 仅 supported 为对象，含 registrationLabel、distroId、osId、rootfs、release。rootfs 含 device、inode；release 含 source（etc 或 usr_lib）、device、inode。两组对象身份不得相同。device 与 inode 都是无符号 64 位整数的规范十进制**字符串**，inode 非零，避免 JavaScript 数值精度损失。其余状态为 null。 |
| reason | supported 为 null。其余为下表固定值之一，不含原始文件内容、路径、凭据或宿主错误文本。 |

| 状态 | reason |
| --- | --- |
| missing | registration、directory_handle、release_handle、release_id |
| denied | not_authorized、wrong_backend、different_registration、authorization_changed、wrong_directory、wrong_release_file、metadata_unavailable、oversized、unreadable、changed_during_read、malformed_release、unexpected_release_id |

### 三类证据不得互换

| 来源 | 可以说明 | 不能说明 |
| --- | --- | --- |
| 由负责人另行记录的 OnePlus 直接设备基线 | 在已授权、既有登记的 Operit Ubuntu 环境中，以干净环境、固定 /tmp 目录、非交互且无 TTY 的 POSIX shell 读取到 ID=ubuntu；普通 shell UID 2000 的同一固定操作被拒绝。 | 不是新应用发起的调用，不是本模块生成的回执，不证明新 APK 已获得权限或具备桥接、构建、写入、完整终端能力。 |
| 本库的两个合成文件系统夹具 | 通过真实只读文件句柄验证登记与 ID、身份错配、授权变化和只读游标语义。 | 不是 Android 设备，也没有进入 chroot。 |
| 合成 JSON 结果集 | 单独验证 1 种 supported、4 种 missing 和 12 种 denied 的编码，含超出 JS 安全整数范围的身份数值。 | 手工构造的合成状态，不是 17 次真实授权或设备观察。 |

在本 crate 目录执行以下命令，输出应与[17 行合成夹具](tests/fixtures/chroot-read-v1.ndjson)逐字节一致。每行 LF 是示例的分隔符，不属于单条回执。

```sh
cargo run --quiet --locked --offline --example chroot_read_receipts | cmp - tests/fixtures/chroot-read-v1.ndjson
cargo test --locked --offline --all-targets
```

夹具 SHA-256：`9cd9b572dc2ddea0624767eb0af178b0f884254c5c6d22c236888b47789c9032`。Android 接入、登记所有者与权限交接仍需另外验证。
