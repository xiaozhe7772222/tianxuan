# PTY 会话生命周期：v0.46.0 核对与 Rust 边界

[上游提交 4fd6a503](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)。`src/pty/lifecycle.rs` 只处理事件、计时、归属和收尾顺序。它不打开终端、不拥有真实 PID/FD、不调用系统 API，不执行或重放命令。与 PRoot/chroot 的来宾选择、宿主权限、独立 Termux 终端均解耦。

## 源码定位

除 app 内路径外，表中相对路径位于 `runtime/src/main/java/top/wkbin/tianxuan/runtime/`。以下为原始 Git blob，不是编译后对象摘要。

| 原文件 | Git blob |
| --- | --- |
| app/src/main/cpp/pty_native.c | d299f387468c1f8b5f33ebd58f2fba1b7574fc98 |
| app/src/main/cpp/CMakeLists.txt | db992002ca13e45504e0d41cb3d74a748fc353da |
| pty/NativePty.kt | 28f583f092500b9a5833834deb1d1790b63fdedc |
| pty/NativePtySession.kt | f0bb57d7b3f9633ffa8246ea71892d3ff4e03b00 |
| pty/PtyManager.kt | 2328343aa8608d6738d2339c41b10ca0c7a5a8d2 |
| shell/LinuxSession.kt | 712a5370b2edc6d8e6f45884e4811dd5e91f451b |
| shell/ProcessLinuxSession.kt | df4cc49d543a1049635d72e1deacbb7d55ed57e3 |
| shell/InteractiveLaunchSpec.kt | 3e6d46150901ff5d5f28a766ed260ce7a702cae3 |
| LinuxRuntimeImpl.kt | 49b6732901a9c15db49c785926ac472d7d79ac44 |
| RuntimePathManager.kt | c0d33686babd7cd96308082e04907e1fc3e31ba3 |
| proot/ProotCommandBuilder.kt | 9961553b7e9e4ae52c1d151d652a3e019428ddc0 |
| terminal/TerminalProcess.kt | 3cc8583375a56fd789ea2ee2fe924d4bfe0ead3a |
| terminal/TerminalSessionManager.kt | f6a16e5623c89754388f6935fe5351057a657895 |

### 谁拥有哪条路径

- app 的 di/AppModule.kt:143、154–158 和 di/app/KoinModule.kt:180、188–192 把 PtyManager 绑定到 NativePtyManager；runtime 的 di/runtime/KoinModule.kt:267–269 注入 ScriptPtyManager。
- LinuxRuntimeImpl.kt:578–604、643–722：先确认运行时就绪，归一化发行版，必要时将默认 bash 切换为 sh，准备标记、挂载、补充组和可选横幅，再构造两份计划。PreparedInteractive 的 distroId、effectiveConfig、command、fallbackCommand、hostEnvironment、markerFile、markerPath 分别对应目标、会话配置、两种计划、宿主变量、标记的宿主与来宾位置。原生和脚本共用关闭清理回调；启动抛错删除标记并继续抛出，不自动重试。L837–866 的跟踪包装器在关闭的 finally 移除记录；记录移除不证明子进程已退出。
- NativePty.kt:8–16 只测试加载；PtyManager.kt:34–84 在不可加载时可走脚本，走原生后又会再检查一次。可加载不等于七个符号都可绑定，详见[实际发行 APK 证据](../../ops/VERIFY_PTY_JNI.md)。CMakeLists.txt:4 的构建声明也不证明打包文件由该源码得到。模型将未验证状态单独拒绝，仅允许事先确定的回退。Launch 不可复制，opened 消耗这次计划，失败由所有者核实善后，不能盲目再发一次命令。
- LinuxRuntimeImpl.kt:606–641 与 TerminalSessionManager.kt:68–74 的屏幕终端使用 InteractiveLaunchSpec 的 executable、arguments、workingDirectory、environment，TerminalProcess.kt:16–39 由 Termux 管理。不能把它当内部会话；其 pid≤0 的未布局状态、5 秒等待、VT 渲染与项目挂载检查不由本模型处理。

## 七个原生边界

| Kotlin 声明 / C 行号 | 旧实现 | 本检查点 |
| --- | --- | --- |
| openAndExec(argv, envp, cwd, columns, rows) → IntArray；C:36–175 | NativePtySession:28–45 将 command 变 argv，hostEnvironment 变 KEY=VALUE 数组，宿主 cwd 为 /。实际使用 openpty 再 fork；初始列行各自非正时回到 80/24。父进程关闭 slave、释放字符串、返回 [masterFd, childPid]。 | Window::initial 区分默认与后续缩放，拒绝大于 65535 的正数而非截断。Opened::Native 严格匹配两项、fd 非负、pid 大于 1；排除 PID 1 是额外保护。ID 不存作后续授权。 |
| readFd(fd, buffer) → Int；C:178–192 | 空引用/分配失败返回 -1，零长返回 0，从 master 读后仅复制有效前缀。NativePtySession:61–89 负数结束，0 无输出，正数送入 8192 字节读流，IOException 当 EOF，取消重抛。 | Io::Read 和 finish_io 校验计数。0 只报 NoProgress，不自旋；宿主识别真正 EOF 或错误并完成尾部处理。不把 EOF 视为已经退出或 reader 已停止。 |
| writeFd(fd, buffer, offset, length) → Int；C:194–214 | 空引用、越界、分配失败返回 -1；长度非正返回 0；成功按实际写入量推进 offset，无固定 8 KiB 限制。NativePtySession:110–119 在循环前检查 closed。 | 单次请求为正且不超过有符号 Int 上限；空粘贴由调用方略过。记录 accepted、remaining，部分写后须重新申请控制槽；关闭、退出或读侧结束后不继续。0/负数停止，超报占用保留待核实。 |
| resizeFd(fd, columns, rows) → Int；C:216–224 | 原 C 维度转换同打开，实际调用方 NativePtySession:121–125 先限制列 20–400、行 5–200，忽略系统调用的 0/-1。 | Io::Resize 返回归一化尺寸，按 0/-1 明确报告成功或失败。 |
| killPid(pid, signal) → Int；C:230–236 | 非正 PID 拒绝，旧代码先尝试进程组，再尝试单 PID。NativePtySession:107–108、150–163 中 0 是探活，关闭时先 HUP，宽限 500 ms，再探活并可请求强制停止。interrupt:127 是字节 3，并不是这里的信号。 | 仅表达 RequestGracefulStop / RequestForceStop 的一次性所有权请求。不得以 PID 存在证明归属；Unknown 不请求停止。Io::Interrupt 占一个写槽且仅 1 字节。 |
| waitPid(pid) → Unit；C:244–252 | waitpid 阻塞且未返回状态；NativePtySession:98–101 的 reaped CAS 在调用前置为真，仅说明尝试一次。 | 观察 OwnedExited 不代表已回收。ConfirmReap 必须收到对应的完成证据；旧 void 返回无法证明回收成功。 |
| closeFd(fd) → Unit；C:238–242 | 非负才调用关闭，不报告状态。NativePtySession:164–169 即使读任务等待 1000 ms 超时也继续关 fd，再关通道、取消 scope、尝试回调。 | 改为等回收、读任务真停止、读和控制槽都为空，才依次声明 ReleaseTransport、FinishOutputAndScope、CleanupMarker；无标记也须由所有者确认无需处理。超时不是释放授权。 |

**启动和失败仍属宿主职责**：C:45–96 处理数组、单项空引用、JNI 字符串和清理，每数组上限 100000，JNI 字符串不是任意标准 UTF-8 字节。C:118–147 的转换失败或 fork 失败有资源清理；C:149–164 的建会话、控制终端、标准流重定向、继承描述符收口、切换工作目录和执行并非逐项返回成功凭据。C:36–43 对旧内核的描述符收口有上界。执行失败子进程以 127 结束；父进程返回数组不是执行成功握手。C:171–174 分配/填写回复失败也不能断言没有子进程或描述符。Rust 这里不实现这些宿主操作。

## 状态、回退与增强

- NativePtySession:50–61 的 sanitizer、readinessTracker、utf8Decoder 已在 NativePtyTextReader 单独编排。outputChannel 容量为 1024 帧，输出字段 stream/text；原生只发 STDOUT。readinessState:135–148 传 foreground=null、scrollbackHasOutput=true、状态按 closed 判定，resetReadiness 只重置追踪。不能以提示符推断释放条件。
- 原 closed、reaped、readerJob、sessionScope、cleanupCallback 分别拆成 closing、退出观测与回收确认、独立读完/读任务停止、输出与作用域收尾、标记清理。自然 EOF 不必代表子进程已死；自然退出后允许残余输出排水，确认回收后也会安排收尾，而旧版自然读结束不负责完整关闭。主动关闭不再开始新 I/O。关闭与回收声明在单个串行所有者下处理，不能跨线程并发驱动两份状态。
- 脚本兼容路径：ProcessLinuxSession.kt:26–117 在宿主 / 目录启动，清空继承环境后应用 hostEnvironment，合并 stderr，读取 4096 个 UTF-16 单元而非原生字节数，保留 ANSI；pid=null，存活依赖 Process。写后 flush，缩放优先回调，其次才看 allowSttyResize。ProotCommandBuilder.kt:126–155 与 LinuxRuntimeImpl.kt:753–777 的脚本、标记与外部缩放是旧适配层，不是新会话状态机。原版关闭先取消 reader/scope、请求终止、限时 500 ms 后可强停，再关闭输出和清理。Rust 共用更严格的确认顺序，并不模拟旧阻塞 API；是否允许协议缩放仍由宿主验证。
- 固定内存：只允许一个读、一个写/调整/中断和一个生命周期请求分别在途。宿主为每次启动分配永不复用的非零 generation，内部 serial 溢出拒绝继续。重复、过期、其他代次回执不能释放槽位。宿主必须在执行动作前重新核实归属和权限，动作票据只用于关联回执，并不授予任何系统能力。
- 使用宿主给出的单调毫秒值，不读系统时钟。主动关闭宽限 500 ms 从完成回执开始；收尾排水 1000 ms 从确认回收开始。另加 1000 ms 未确认动作及强停后等待的告警窗口。RecoveryRequired 表示保留资源等待宿主核实，绝不自行重放、伪造成功或复用描述符。没有调度器、存活探针、系统回收或真实输出队列，不能据此承诺 1 秒以内必然关闭。

## 复现

在本 crate 目录运行（Rust 1.85.1，Android 目标标准库已安装）：

```sh
cargo fmt --check
cargo test --locked --offline
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline --release
cargo build --locked --offline --release --target aarch64-linux-android
```

新增 15 项测试，其中一项枚举关闭、退出、读完成、读任务停止请求、控制完成五个输入的 120 种顺序。全库 57 项在 debug 和 release 各通过一次。交叉构建只产生 Rust rlib，不是 Android 可装 APK、可动态加载的库或设备实测。
