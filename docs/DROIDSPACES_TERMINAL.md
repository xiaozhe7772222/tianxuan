# 连接正在运行的 DroidSpaces：仅限手动终端

在「启程准备」选 **直连 DroidSpaces 终端 · 不导入**，或在独立的「天玑」终端顶栏点 **DroidSpaces**。打开页面、填写信息、生成或复制公钥都不会拨号。只有点击「已授权，连接原项目」才尝试一次连接。

这会在原容器里新开普通用户的交互式 `/bin/sh`。起始目录就是已有项目，不解包、不复制、不挂载、不切换默认 PRoot。**不会接回 DroidSpaces 已打开的终端标签或正在运行的前台命令**。当前也不会把这个目录注册成天玄的本地工作区；原生文件树、Git 面板、构建和 Agent 工具不会自动使用它。终端有该用户的文件访问权限，不是目录沙箱；在这里手动修改文件会改到原件。

## 已有服务才连接

- 前提是你已在运行中的容器配置并允许**仅本机**的 OpenSSH 服务，能从 Android 的 `127.0.0.1` 直接接入。应用不启停服务或容器，不自动配置网络、端口映射或权限，不发现或扫描端口。请不要为了连接而把 SSH 开放到局域网或公网。
- [官方网络说明](https://github.com/ravindu644/Droidspaces-OSS/blob/19520652a238d860faebc1b4115a16e11b757dd2/Documentation/Features.md#networking)中 Host 与 Android 共用网络栈；该版本默认是 NAT，容器回环地址不一定是 Android 的回环地址。仅有 Host 设置不等于已经开通或授权 SSH。天玄只限制自己的目标地址，无法从客户端核实服务是否也在监听其他网卡。
- 请选择专用普通开发账号，不使用管理账号。用户名以小写英文字母或下划线开头，仅含小写字母、数字、下划线或短横线，最长 32 位；真实与有效 UID 必须相同且在 1000 至 60000 内，主组不能是 0。服务须允许分配 PTY、使用公钥认证，支持 ECDSA P-256 主机密钥和临时授权行中的限制选项。容器需有 POSIX 登录 shell、`/bin/sh`、`id` 和 `/usr/bin/setpriv`。没有这些条件时请保留现有终端，不要改用高权限账号。
- 在 **DroidSpaces 自己的终端**核实 `id -un`、`id -u`，在原目录执行 `pwd -P`。用 `ssh-keygen -lf /etc/ssh/ssh_host_ecdsa_key.pub -E sha256` 查看本地服务器的 ECDSA 主机**公钥**指纹（非默认服务请用它实际配置的公钥文件）。只填以 `SHA256:` 开头的指纹字段。不要粘贴密码或私钥。

## 配对与断开

1. 填普通用户名、1024–65535 之间的本机端口、项目的物理绝对路径和主机指纹。支持中文、字母数字、空格及 `_.+@-`；不含额外斜杠、点路径段或其他特殊字符。路径最多 512 个 UTF-8 字节。
2. 点「生成临时公钥」，核对目标后复制公钥。将整行**追加**到上述普通用户的 `~/.ssh/authorized_keys`，保留原有行与限制前缀，勿覆盖文件。OpenSSH 不支持行内限制时不要删除限制来继续。公钥受来源地址、用途与登录时限限制，参见 [OpenSSH 授权行选项](https://man.openbsd.org/sshd.8#AUTHORIZED_KEYS_FILE_FORMAT)。
3. 十分钟内点「已授权，连接原项目」。天玄先验证主机指纹，再进行公钥认证，拒绝免认证的服务。随即在同一个 PTY 验证账号与目录；通过才开放键盘输入。目录不存在、解析到别处、指纹不对或无 PTY 权限均拒绝，不切换到其他目录或 PRoot。连接时可取消。不会自动重试或保存连接档案。
4. 首次请先核对 `pwd -P`、`id -u` 与原项目里的无敏感标记，再动手。这里只显示起始目录，之后用 `cd` 切换的目录以终端自身为准。支持硬件键盘、软键盘、常用按键和纵向回看；远端控制序列不能读写 Android 剪贴板。
5. 断开或返回后，在容器中移除本次以 `tianxuan-` 和到期时间标注的公钥行；失败或取消也应清理已追加的行。客户端私钥只保留在内存中，完成签名即释放，下一次需重新生成。**公钥到期或移除只阻止新登录，不会踢掉现有连接。** 断开关闭本次 SSH 连接，不停止容器和 SSH 服务；前台进程可能随终端断线退出，不保证后台存活。

## 路径选择与验收

DroidSpaces 的 [TerminalSessionService](https://github.com/ravindu644/Droidspaces-OSS/blob/19520652a238d860faebc1b4115a16e11b757dd2/Android/app/src/main/AndroidManifest.xml) 没有导出。[外部终端登录](https://github.com/ravindu644/Droidspaces-OSS/blob/19520652a238d860faebc1b4115a16e11b757dd2/Documentation/Installation-Android.md)与 [CLI 管理守护进程](https://github.com/ravindu644/Droidspaces-OSS/blob/19520652a238d860faebc1b4115a16e11b757dd2/Documentation/Linux-CLI.md)涉及宿主管理权限，不是普通 Android 应用可直接采用的项目授权接口。上述方案是用户主动启用的标准 SSH 客户端，不是 DroidSpaces 官方专属 API；不要求向天玄授予 Root。

生产路径为独立非导出的 Activity → `GuestLogin` → 已固定主机指纹的 SSHv2 → 受 `no_new_privs` 约束的普通用户 PTY。没有宿主执行桥、代理转发、端口转发、远端绑定或 Agent 工具接口。`no_new_privs` 限制通过执行文件获取新权限，不撤销已有文件权限、用户组或服务访问权。

- JVM：`GuestTerminalTest` 验证输入、指纹、一次性密钥、UID 与目录回执。`GuestOpenSshTest` 默认为跳过，仅在可丢弃的 Linux 普通用户测试环境中显式设置 `TX_TEST_LOCAL_GUEST=1` 才尝试本机 OpenSSH 全链路；`auth` 仅适用于明确限制 tty 组变更的夹具，断言认证后 PTY 失败关闭。不要提升权限来绕过。
- 此次验收：Linux UID 1000 + 回环 SSHv2 测试服务（AsyncSSH 2.24.2，仅接受夹具指定命令）+ 真实 PTY 通过了原路径读写、中文带空格路径、调整窗口尺寸和 `NoNewPrivs` 检查。OpenSSH 10.0p2 的独立夹具通过指纹与公钥拒绝检查，正确公钥通过身份认证后，测试机不允许该普通用户服务变更 PTY 的 tty 组，故未验证 OpenSSH 完整交互。
- 尚需在目标平板验收：已有容器与普通账号、仅本机服务、Android 的回环可达性及算法支持、原目录标记、中文输入与窗口变化、错指纹与断网关闭、退出后原容器仍运行。不能把开发机夹具当作实机结论。
