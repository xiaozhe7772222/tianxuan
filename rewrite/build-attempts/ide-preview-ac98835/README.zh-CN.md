# 独立预览 0.1.10+11：离线验证止于 ARM64 AOT

**没有 APK。** 本次复核提交 `ac9883508685717e4e490009c24c1fcad10776c1` 的源码、自动化测试和未组包产物。未运行 Gradle、R8、lint、签名、zipalign、安装或设备命令。旧独立预览和正式应用没有改变。没有真实项目、WebChat、模型、PTY、Root 或 chroot 验收。

## 哪些是实际运行结果

- [双父与五棵输入树](input-check.json) 按 Git blob、文件模式和 [273 个文件摘要](source.sha256) 全检，合计 4,435,406 字节。UI 92、应用 57、agent-core 9、android-bridge 3、workspace-archive 112。输入门里的 false 描述运行前的检查点。与 0.1.8 的 Android 目录、应用工具、应用锁和 agent-core 相同；Rust 桥新增本地 workspace-archive 依赖。未重跑 0.1.9。
- Flutter UI 和应用均通过严格分析（含各自测试与工具/诊断）。单并发 [Flutter 逐名结果](test-results.tsv) 共 43 份文件，UI 367、应用 94、诊断 2，**463/463**。保留 [0.1.8 原 342 项](../ide-preview-01c9836/test-results.tsv)，新增目录 18、快速打开 24、首帧返回 15、合成自检 8、只读组件 56。与[预检名称](../../tests/post018-budget/README.zh-CN.md)逐项比较，缺名和额外名字均为 0。
- 用固定种子 241129，单并发对上述八个新增文件重新乱序测试，UI 57、应用 64；121 项与差集逐名相同，只算重复验证。首帧返回用 Flutter 框架事件模拟，未验证 Android 预测性返回或真实生命周期。
- 本机 x86_64 Linux 上，三个 Rust crate 分别执行 `cargo test --locked --offline --jobs=1 --target-dir <private-target> -- --test-threads=1`。按 [172 个唯一名](rust-test-results.tsv)核对：agent-core 3、android-bridge 5、workspace-archive 164；未跳过、未过滤。另有 workspace-archive 的 `src/pipeline.rs` 第 7、11、18、26 行四个 compile_fail 文档测试通过。初版日志解析器只认识普通测试而停止；三个 Cargo 退出均为 0，按同三份原日志逐行复核，四项文档测试独立记录，未重跑 Rust 测试，不加进 172 或 463。

## 产物范围

[执行回执](attempt.json)含锁、工具引用、私有日志摘要、重复测试和中间产物。工具版本与归档沿用 [01c9836 固定配置](../ide-preview-01c9836/pins.json)。各工具命令启动于新的网络命名空间，仅启用并检查 lo；独立 HOME、Pub 缓存副本与 Cargo 离线模式。应用 Pub 使用 `--offline --enforce-lockfile`，独立 UI 锁单独核验。Flutter 通过已校验工具快照执行，传入 `--suppress-analytics --no-version-check`，测试使用 `--no-pub --concurrency=1 --reporter expanded`。只读 [依赖缺件快照](../../tools/restore-layout/local-audit.json) 独立于本轮；未启动 Gradle 验证依赖闭包。

1. 初次 ARM64 Rust 发布模式库虽编译成功，但出现 9 处本地源码根前缀，**拒绝作交付物**。源码、锁、NDK API 29 链接器及 `node tool/stage-native.mjs` 不变，用全新目录重新编译；增加且仅对重编设置环境变量 `RUSTFLAGS=--remap-path-prefix=<fresh-source-root>=.`。其中占位符是包含 rust、tablet_app 的本次全新五树源码根的绝对路径。不是事后改二进制。重验 9 处均为相对源码路径。只交付这个重映射版本。
2. NDK 的 `llvm-nm --dynamic --defined-only` 实查三项定义，见执行回执。任务版本、任务转换和合成自检分别导出。启动任务策略与用户显式按键自检分离。五个合成场景中的三项是模拟故障处理，不是系统授权、真实项目或 Android 运行成功。这里只证实 ARM64 符号和本机测试，未从设备调用。
3. Flutter 按 release、android-arm64、minSdk 29、无混淆、无图标裁剪执行 `android_aot_bundle_release_android-arm64`。逐一核查 [声明输入](aot-inputs.sha256) 中项目 25、Flutter SDK 697、Pub 488 项。入口包含合成自检。只读预览组件的三个 Dart 文件虽在源码中并接受组件测试，但不在此次 AOT 声明输入里；没有注册生产宿主或入口，不能据此称用户可选择真实文件。
4. [11 项中间产物](staged-inputs.sha256)：八个 Flutter 资源与 0.1.8 同字节，另有 app.so、构建标记、重映射 Rust 库。分别检查两份小端 ELF64 AArch64 的全部 PT_LOAD。[逐段记录](capsule-audit.json)包含文件偏移、虚拟地址、长度和对齐；另对整个未压缩 tar、各载荷与展开后的 NOTICES.Z 检查已知本机路径和敏感标记（UTF-8、UTF-16LE、UTF-16BE）。这是对已知标记的复查，不是通用漏洞或秘密扫描。这里不是成品 APK 的 ZIP 对齐。小封套另存，不入 Git：仅这 11 项、README.txt、同字节 SHA256SUMS 以及父目录。USTAR，时间戳、UID、GID 归零，gzip 级别 9、无内嵌文件名；两次生成结果相同，逐成员回读与外部清单一致。它既没有 Flutter 引擎，也没有签名密钥，不能安装。
