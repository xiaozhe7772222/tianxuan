# 天玄 0.1.12+13：离线实测与 ARM64 中间产物

本次只验证提交 `91182557b4860b7e2de8f74d4107e6c69847c8d0`。**没有生成 APK。** 未启动 Gradle、R8、Android lint、签名、zipalign、安装或设备命令，也未验证真实聊天、在线模型、用户项目、WebChat、PTY、Root 或 chroot。

## 相对 0.1.11 的变化

- [输入预检](input-check.json)列出 6 个新增文件和 6 个改动文件，没有删除项。按实际内容和文件模式重算 Git blob、目录树和递归清单，覆盖 [515 个文件](source.sha256)、7,057,381 字节。UI 99 件、应用 63 件；三个 Rust 目录分别 237、4 和 112 件，均与[上次](../ide-preview-496b30e/README.zh-CN.md)相同。应用锁及 3 份 Cargo 锁不变。
- 上次固定套件之外失败的 `zoom_line_test.dart` 已纳入本次套件。测试文件 SHA-256 仍为 `cf20566e8f1c2ccf2e16d02defa7620258a7794163c510b432c55c13dd83d75d`。同一用例在模拟 840×400 dp、键盘占 304 dp、文字倍率 1.6、缩放到 28 sp 时，验证可编辑区能容纳一整行，选区框未被截断，焦点和文本保留，未额外写文件。本轮**通过**。上次的失败来自独立试验，不是上次 528 项中的一个；这里沿用[上次失败回执](../ide-preview-496b30e/attempt.json)，未重跑旧版或推断真机表现。
- 应用把 IDE 会话区域接到预算预检与两条**只读合成会话**。Dart 侧现在有 `tianxuan_builtin_chat_item_v1` 的可选符号查找路径；示例编号 3、7 分别读取 5、3 个字（含头部）。十个新增用例覆盖版本与符号异常、损坏数据、检索与返回、旧操作失效、后台/遮挡及窄窗大字。应用测试使用受控读取器；不能据此宣称 Android 库已在设备载入、能访问用户历史或能发送消息。

## 实际执行结果

1. 两组 Dart 严格分析均无诊断。[Flutter 逐名记录](test-results.tsv)合计 **549/549**：UI 44 个文件 431 项，应用 7 个文件 116 项，另有 1 个文件 2 项单独诊断。原 528 个名字全部保留。新增跳行焦点 1 项、前述缩放裁切 1 项、其余缩放与布局 9 项、合成会话 10 项。未另跑乱序。
2. [Rust 主机逐名记录](rust-test-results.tsv) **565/565**：agent-core 384、独立示例 session_probe 3、android-bridge 14、workspace-archive 164。本次重新执行，而非复制旧的成功状态；各目标均无失败、忽略或过滤。另有 [5/5 文档测试](rust-doc-results.tsv)，其中 1 项正向、4 项预期编译失败，错误码按源码声明列出，不计入 565。
3. [执行回执](attempt.json)含 14 个阶段的退出码、耗时、私有日志 SHA-256、工具及各组实际结果。按原日志次序和终行复核完整名字集，分别与预检比较，无缺失、重复或额外名字。预检中“未运行”的字段仅描述开始前的状态。未提交设备信息或含本地路径的原始日志。

## 运行边界和复查方法

- 工具版本 Flutter 3.50.3、Dart 3.14.3、Rust/Cargo 1.85.1、Node 24.24.0。恢复工具及固定依赖与后续离线执行分开。沿用[公开档案摘要](../ide-preview-01c9836/pins.json)。Android 仅恢复官方 NDK 30.0.15729638：全档 737,229,785 字节，对照 9,355 个文件和 37 个相对链接，核对 API 29 链接器和符号工具。没有下载其他 Android SDK 部件，也未检查 Gradle 依赖是否齐全。
- 对照锁文件核验 113 份不同的 Pub 归档（工具锁 101、应用锁 27），逐件检查所用的 10,555 和 3,723 个展开成员。UI 临时副本从应用锁执行 `dart pub get --offline`，生成的 25 项为应用锁子集；应用执行 `dart pub get --offline --enforce-lockfile`。Cargo 核对 24 份外部归档和 1,206 个成员，排除 24 个本机生成的 .cargo-ok 标记。
- 14 个执行阶段逐个建立网络命名空间，只启用 lo。UI 和应用分析分别使用 `dart analyze --fatal-infos lib test tool` 与 `dart analyze --fatal-infos lib test diagnostics`。通过已核 Flutter 工具快照禁用遥测和版本检查；测试参数为 `test --no-pub --concurrency=1 --reporter expanded test`，另对 `diagnostics/fixture_behavior_test.dart` 执行同样的命令。
- 主机为 x86_64 Linux。三组 crate 使用 `cargo test --locked --offline --jobs=1 --target-dir <host-target> -- --test-threads=1`，在 agent-core 之后另加一次 `--example session_probe`（放在参数分隔符前）。关闭增量，dev/test 调试信息级别为 0。使用全新独立目标目录。
- ARM64 库在同源干净副本上执行 `node tool/stage-native.mjs`，采用锁定、离线的 Cargo release 与 NDK API 29 链接器。编译前设置 `RUSTFLAGS=--remap-path-prefix=<fresh-source-root>=. --remap-path-prefix=<private-cargo-home>=.cargo`，两个占位符分别代表新副本根及本轮 Cargo 缓存根。未事后修改二进制。用 `llvm-nm --dynamic --defined-only` 复核五个文本符号。
- Flutter 目标 `android_aot_bundle_release_android-arm64`，入口 `lib/main.dart`、release、minSdk 29、关闭图标裁剪和 Dart 混淆。[声明输入](aot-inputs.sha256)共 1,214 件：项目 29、SDK 697、Pub 488；新增会话读取及面板两个 Dart 文件。三件尚未注册的文本选择组件、视图和通道不在声明输入中。声明输入不证明每一行机器码均保留。
- 9 个 Flutter 声明输出、构建标记及独立 Rust 库，组成 [11 项中间产物](staged-inputs.sha256)。八项 Flutter 资源与上次字节相同，本轮重编的 Rust 共享库、app.so 和构建标记摘要均与 0.1.11 不同。Rust 共享库从 716,472 B 增至 716,488 B；两份回执记录的四个可装载段布局一致，不表示段内容一致，不能据此解释这 16 B 的差异。两件 ELF64 AArch64 的段范围、偏移与地址同余、读写执行标志、对齐逐段列在[静态复核](capsule-audit.json)，不等于 APK 的 ZIP 对齐。
- 私有封套不入 Git，只含 11 件、README.txt、同字节 SHA256SUMS 和父目录。归零时间及 UID/GID，USTAR、gzip 级别 9、无内嵌文件名。对相同载荷序列化两次，再逐成员回读；这不是重新编译了两份。核查解压 tar、每一载荷和展开后的 NOTICES.Z，21 个明确的本机路径与敏感标记在 UTF-8、UTF-16LE、UTF-16BE 下均未命中。另对两侧有斜杠的通用 workspace 前缀，依据本次实际 ELF 与固定公开源码重新定位到三处：两条样例字面量和一组相邻的展示前缀。其余没有命中。桥库中 LLD 版本字面量（含上游工具构建路径）在固定官方 NDK 的链接器本身逐字节匹配。该检查不作普遍无泄露保证。

在本目录执行 `sha256sum -c RECEIPTS.sha256` 可核公开文件是否改变。核实执行本身还需要私有原日志、工具、输入副本和中间产物。封套无 Flutter 引擎与签名密钥，不能直接安装。
