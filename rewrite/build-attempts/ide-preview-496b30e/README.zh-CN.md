# 独立预览 0.1.11+12：源码实测与 ARM64 中间产物

仅对应提交 `496b30ecc18314b62a14a54d4d3047d599a1382c`。**没有 APK。** 此次没有运行 Gradle、R8、Android lint、签名、zipalign 或设备命令。没有验证可安装性、Android 交互、真实项目、WebChat、在线模型、PTY、Root 或 chroot。

## 哪些结果来自本轮执行

[输入检查](input-check.json)记录预检时的声明及父提交，不能当成测试结果。五棵产品树的 [509 项源码](source.sha256)合计 7,004,040 字节：UI 96、应用 60、agent-core 237、android-bridge 4、workspace-archive 112。按目录名、文件名、模式和真实字节重建 Git blob、tree 及递归清单。相对 [2a84916 的实测源](../ide-preview-2a84916/README.zh-CN.md)新增 6 件、改 7 件、未删文件。应用侧只改版本。

- 两组 Dart 严格分析均无诊断。[Flutter 逐名结果](test-results.tsv) **528/528**：UI 41 文件 420 项、应用 6 文件 106 项、另 1 文件 2 项显式诊断。与上次 508 项逐名对照，仅新增 UI27 的 `wrap_reading_test.dart` 20 项。没有混入 UI28。单并发按默认顺序执行，未另跑乱序；组件测试不能证明真机行为。
- [Rust 主机逐名结果](rust-test-results.tsv) **565/565**：agent-core 384、独立 session_probe 示例 3、android-bridge 14、workspace-archive 164。每一目标都核对声明数、通过名、结束行，失败、忽略和过滤数均为零。上次 553 个名字全部保留；新增 R56 chat 7 和 R57 builtin_chat 5 个合成测试。另有 [5/5 文档测试](rust-doc-results.tsv)：正向示例 1 项、预期编译失败的反例 4 项。后者登记源码声明的错误码，不计入 565。
- [执行回执](attempt.json)记录 14 个命令阶段及各自退出码、耗时、私有原日志的 SHA-256、依赖和产物。每个阶段使用独立网络命名空间，仅启用 lo。按实际日志解析终态，再与事先固定的完整名字集核对；不存在漏名、重复或多名。没有上传带工作区绝对路径的日志。

### 固定套件之外的一项已知失败

UI29 后续实验使用与本提交完全一致的 96 件 UI 源，再加一份未纳入本提交的 `test/zoom_line_test.dart`。核对该实验的输入摘要、独立测试源码和失败日志后确认：这一项 **0/1**，不在上面的 528 项中，也不能因 528 通过而略去。模拟视口 840×400 dp、键盘占 304 dp、余高 96 dp；菜单和双指缩放至 28 sp，文字倍率 1.6。单行高度 69 dp，但 RenderEditable 仅 39 dp，出现裁切。仅为合成组件范围；不推断真机表现，也不声称本版已修。测试名、SHA-256 与实测值见执行回执的 `outsideFixedSuites`。

## 运行条件

1. Flutter 3.50.3、Dart 3.14.3、Rust/Cargo 1.85.1，沿用[已核工具归档](../ide-preview-01c9836/pins.json)。工具锁 101 项和应用锁 27 项合计 113 份不同 Pub 归档，逐一与展开文件核对，分别检查 10,555 和 3,723 个成员。UI 独立副本用应用锁做初值，`dart pub get --offline` 后 25 项为应用锁子集；应用 `dart pub get --offline --enforce-lockfile`，保留原锁。Cargo 核对三个锁及 24 个外部 crate、1,206 个归档文件，另排除 24 个 Cargo 生成的 .cargo-ok 标记。未重新检查 Gradle 离线依赖是否已补齐。
2. UI 执行 `dart analyze --fatal-infos lib test tool`，应用执行 `dart analyze --fatal-infos lib test diagnostics`。Flutter 直接使用已核快照及包配置，禁用遥测和版本检查；测试参数为 `test --no-pub --concurrency=1 --reporter expanded test`；另将最后一个参数换成 `diagnostics/fixture_behavior_test.dart` 运行显式诊断。
3. Rust 主机为 x86_64 Linux。依次使用三个 crate 的 `cargo test --locked --offline --jobs=1 --target-dir <host-target> -- --test-threads=1`，在核心套件后对 agent-core 单独加 `--example session_probe`（位于分隔符前）。同一全新主机缓存，关闭增量，dev/test 调试信息级别为 0。

## ARM64 静态检查的边界

- 在独立干净副本内运行 `node tool/stage-native.mjs`，由该脚本用锁定、离线的 Cargo 编译 `aarch64-linux-android` release 库，使用 NDK API 29 链接器。编译前设置 `RUSTFLAGS=--remap-path-prefix=<fresh-source-root>=. --remap-path-prefix=<private-cargo-home>=.cargo`，占位符分别表示该副本根目录、该次 Cargo 缓存根目录；没有事后修改二进制。
- `llvm-nm --dynamic --defined-only` 验证 5 个定义。新增的聊天样例符号是 `tianxuan_builtin_chat_item_v1`，当前 Dart 入口并未查找这个符号。只有本地合成输入与主机验证，不能推导 Android FFI 执行成功或可收发消息。
- Flutter 目标 `android_aot_bundle_release_android-arm64`，release，minSdk 29，入口 `lib/main.dart`，关闭图标裁剪和 Dart 混淆。[实际声明输入](aot-inputs.sha256)含项目 27 项、Flutter SDK 697 项、Pub 488 项。会话预算的两个 Dart 文件在内；尚未注册的只读文本组件、通道和视图共 3 件不在内。声明输入不等于每一行都保留在最终机器码里。
- 9 个 Flutter 声明输出，加构建标记和独立 Rust 库，组成 [11 项中间件](staged-inputs.sha256)。与 [0.1.10+11 旧 AOT](../ide-preview-ac98835/README.zh-CN.md) 相比，8 项资源逐字节相同，app.so、Rust 库和构建标记不同。两件 ELF64 AArch64 的 [所有可装载段](capsule-audit.json)逐一核对文件范围、地址同余、对齐及无同时可写可执行段；这不是 APK 的 ZIP 对齐检验。
- 未入库的私有封套只含这 11 件、README.txt、同字节 SHA256SUMS 与父目录。归零 UID/GID 和时间戳，用 USTAR 和无内嵌文件名的 gzip 级别 9 独立序列化两次，再回读各成员；两次字节完全相同。检查解压后的 tar、逐件载荷及解压后的 NOTICES.Z，18 个明确的本机路径与敏感标记在 UTF-8、UTF-16LE 和 UTF-16BE 下均无命中。另一个宽泛前缀有三次命中，见下文。不作通用无泄漏保证。它不含 Flutter 引擎，不能直接安装。

### 宽泛路径检查的三处命中

首次严格扫描遇到两侧带斜杠的通用 `workspace` 前缀时停止，未发布封套。保持源、ELF、归档字节不变，锁定封套和桥库摘要，逐件复查所有命中。桥库 `.rodata` 文件偏移 11528、11610 分别与 `rust/workspace-archive/src/samples.rs` 第 121、145 行的公开合成样例字面量完全相同；14066 的字节与 `guest_display.rs` 第 73、74 行两个相邻展示用前缀拼接一致。解压后 tar 的三项命中均等于该成员起点加对应偏移。没有额外或无法解释的命中。[审计记录](capsule-audit.json)保留偏移、字面量长度和摘要；不允许其他版本直接沿用本次偏移。

离线核实公开文件：在本目录运行 `sha256sum -c RECEIPTS.sha256`。该校验只检查固定文件是否变动；复验执行过程还须核对原日志、工具和源码副本，不能由表格反推执行或真机结果。
