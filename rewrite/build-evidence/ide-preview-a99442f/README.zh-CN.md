# 平板 IDE 预览 0.1.6（7）：云端离线构建回执

固定提交 `a99442fafe6ebd22ba3c7df84490cd64cc01891f`，基于 v0.46.0 的独立预览。新增明亮语法着色、组合输入保护、超限时整稿退回纯文本。本文记录**源码、离线测试和已签名归档，不含设备安装或交互结论**。

## 安装包与变化

- `top.wkbin.tianxuan.rewrite`，0.1.6（7），17,975,050 字节。两处构建输出逐字节一致，SHA-256 `5499c69268a147d1e357f483eafa890fc7fc911a9b044c6732c4045f7f259aa2`。与上一包等长，不能只比较长度。
- [核验记录](apk-checks.json)：Build Tools 37.0.0 `apksigner verify --verbose --print-certs` 确认 v2、一个签名者，原 Android Debug 独立预览证书 SHA-256 `82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250`。不包含密钥，不是正式版签名或正式更新验证。
- 仅 arm64-v8a，minSdk 29、targetSdk 37、compileSdk 37.1（minor 来自 Gradle 配置）；启动入口 FlutterActivity，allowBackup=false，未声明 debuggable、INTERNET。唯一使用的权限是包内动态接收器签名权限。核对 ZIP 条目唯一性、CRC、8 个 Flutter 资源，以及 `zipalign -c -P 16 4`。
- 两份原生输入和引擎来自本次 AOT、本次 Rust 编译与已校验引擎依赖。逐个核对 AGP 合并库、同一 NDK `llvm-strip --strip-unneeded` 的独立输出、AGP 剥离结果和包内成员。三库都是 ELF64 AArch64，所有 LOAD 的边界、同余、二次幂对齐与至少 16 KiB 检查通过。Rust 保留两个既定任务策略导出。这不是在 16 KiB 设备运行的证明。
- [对照上一包](apk-delta.json)：先核对 [0.1.5 回执](../ide-preview-dcd02aa/README.zh-CN.md)的整包摘要和预览签名指纹，再逐项比较 [64 个解压条目](apk-entries.sha256) 的路径和 SHA-256。零增删、62 项未变，仅 AndroidManifest.xml 和 lib/arm64-v8a/libapp.so 改变。aapt2 展开的清单仅版本号和版本名有差异。Rust 输入字节不同，剥离后包内字节相同。

### 着色证据的范围

`syntax_editing.dart` 和 `syntax_lexer.dart` 都在 AOT 声明输入中。另按 `syntax_editing.dart` 的 7 个状态字符串逐个在两个 APK 的 `lib/arm64-v8a/libapp.so` 中按 UTF-16LE 完整匹配。每个字符串在 0.1.5 中出现 0 次，0.1.6 中出现 1 次：

- 纯文本：无着色区间
- 语法着色：处理中
- 语法着色：明亮
- 纯文本：正在组合输入
- 纯文本：超过着色长度
- 纯文本：着色区间过多
- 纯文本：着色暂不可用

这只证明归档含有相应字节。Flutter 控件测试另行检查实际排版输入；两者都不能替代平板实测。应用入口仍创建 `Directory.systemTemp` 中的全新示例，`IdeShell` 只收到示例控制器，未注入真实项目、运行时后端、Root/chroot、PRoot、PTY、模型服务或 WebChat。运行环境展示组件不等于后端已接入。

## 从固定源到组包

1. [输入门](input-check.json)核实双父 `dcd02aa81b62c27e18b6c8481f6bd4b52a484100` 与 `6e7261d5fc0d94918fc03b5be3cb2ec5f34fa0b8`。仅导出四棵产品树，按每个 Git blob 的前缀、长度、对象 ID、执行位和 SHA-256 核验。[136 项源码](source.sha256)，共 1,581,328 字节，清单 SHA-256 `919aae4ca262e47a3f9cdc775fe8cbed650c53f7a080342d1d8310ab4129e472`。独立 UI 审阅双向匹配 78 项，应用 46 项，Rust agent-core 9 项，android-bridge 3 项。
2. 对照 0.1.5，UI 改 4 项、新增 10 项；应用只改版本行、增加一份说明。Android 配置、Rust、应用锁文件不变；应用 lib/test/diagnostics 仍与 `b124a5e4edc4087cf4c309ad48b5c3b2664bdcaa` 相同。用按本次树摘要与变更集合独立适配的本地 Node 门二次核对；洁净目录输出与输入记录逐字节一致，上一版目录和生成产物目录被拒绝。输入门的三个 false 仅描述预检本身，未修改旧门。
3. 洁净源、应用测试及 AOT、独立 UI 测试、Gradle 各用分离副本。编译前后重验源码和执行产物。[1,208 项 AOT 声明输入](aot-inputs.sha256)包括 22 个项目 Dart 库文件与应用 pubspec，另有 697 个 Flutter SDK、488 个包缓存文件，与上版外部输入一致。声明记录不是完整的文件系统访问清单。
4. [11 项预置输入](staged-inputs.sha256)为 9 个 AOT 声明输出、.last_build_id 与 Rust ARM64 库。按摘要复查复制结果，AOT 放入 tablet_app/build/app/intermediates/flutter/release，Rust 放入 Android 主源集 arm64-v8a。相对上一版只改变 .last_build_id、app.so 和 Rust 原始库。[共用清单](reused-inputs.sha256)对应 1,095 个 Maven 文件（844,411,872 字节）、7 份工具归档、15 项 SDK 信息、40 个 Flutter Gradle 输入，逐项复查；另核对 ARM64 Rust 标准库归档。
5. [Gradle 记录](final-tasks.txt)：1m 14s，64 个可执行任务全部执行，含 R8、资源优化、lintVital、原生库与签名。另有 NO-SOURCE、SKIPPED、UP-TO-DATE 标记。Kotlin/AGP 兼容开关与旧 Variant API 仍有弃用警告，构建机仍提示缺少 platform-tools。没有打包其他 ABI。任务数不计作测试数。

## 离线验证

使用 Flutter 3.50.3（框架 493b58a7f990b9f69491a0116208c713946ece77，引擎 95122026668d749d712dbdb069255e7385e5029f）、Dart 3.14.3、Rust 1.85.1、Node 24.24.0、Temurin 21.0.13.1+2、Gradle 9.5.0、AGP 9.3.1、Android 37.1、Build Tools 36.0.0、NDK 30.0.15729638、CMake 3.22.1。复用已校验的本地依赖和协议禁止下载的缓存；不读取用户级 Gradle 初始化脚本。使用空外部环境和私有临时目录，核实隔离网络命名空间只有回环网络，Flutter 使用锁定的 flutter_tools.snapshot，禁用统计与版本检查。应用阶段关键参数如下，不包含环境隔离封装：

```sh
dart --suppress-analytics pub get --offline --enforce-lockfile
# 对应 NDK 的 aarch64-linux-android29-clang；脚本锁定 --release --locked --offline。
CARGO_NET_OFFLINE=true node tool/stage-native.mjs
dart --suppress-analytics analyze --fatal-infos lib test diagnostics
flutter --suppress-analytics --no-version-check test --no-pub --concurrency=1 --reporter expanded test
flutter --suppress-analytics --no-version-check test --no-pub --concurrency=1 --reporter expanded diagnostics/fixture_behavior_test.dart
flutter --suppress-analytics --no-version-check assemble --output="$AOT" \
  --build-inputs="$LOG/aot-inputs.txt" --build-outputs="$LOG/aot-outputs.txt" \
  -dTargetFile=lib/main.dart -dTargetPlatform=android -dBuildMode=release \
  -dTrackWidgetCreation=false -dTreeShakeIcons=false -dDartObfuscation=false \
  -dAndroidArchs=android-arm64 -dMinSdkVersion=29 android_aot_bundle_release_android-arm64
```

- UI 独立副本以应用锁文件为初始约束运行 dart pub get --offline，仅移除 flutter_lints、lints。共享的 29 个非工程依赖声明相同，UI 包本身相对路径不同。生成锁文件 SHA-256 `7297de7a38ae38abe14bdfc091c4ada0d0b0e7741aba615c4af4bfebd97f7779`。对 lib、test、tool 执行同等严格静态分析和独立 UI 测试。
- Gradle 使用自建本地文件镜像、禁 JDK 下载、Kotlin in-process，`--offline --no-build-cache --no-scan --no-daemon --no-watch-fs --max-workers=2`。在独立生成 AOT 并复查预置输入后，`-Ptarget-platform=android-arm64 -x :app:compileFlutterBuildRelease :app:assembleRelease` 仅排除已单做的 AOT 编译，不跳过 lint。
- 应用 pubspec.lock SHA-256 `b6ada1fb650f87e2f91dfea465cba4f29ec8fcec4049fd93645561e66e1cf530`，rust/agent-core/Cargo.lock `07efbcd6ea4e975fbd91a70da4f4830ee7baec5b9dda28fdcba1f87085655910`，rust/android-bridge/Cargo.lock `f9b5fd4f2df3e6cfcc4c6bcde59ef3f177f5c9985a54a78a9ed406fa984a5ffc`。均对应 [source.sha256](source.sha256) 的固定路径。
- 两次严格静态分析无问题。[逐项测试记录](test-results.tsv)共 27 个文件，248 项全部通过：应用 30、独立 U+FEFF 与同实例旧句柄诊断 2、UI 216。核对加载文件、连续编号、每条测试名和终态。按套件、文件、名称与通过状态，0.1.5 的 190 项全部保留；新增 syntax_editor 6、syntax_lexer 38、syntax_projection 3、syntax_session 11。新增 58 项已包含于总数，不重复累计。

## 真机未测

只有在安装身份、版本、摘要和预览签名匹配，屏幕已亮、已解锁且目标前台唯一时，才对临时示例核对。失焦或不确定即停。不唤醒、不解锁、不抢前台。分别核对 README.md 和 src/main.rs 可见样式与编辑器选项的状态；组合输入保留原生下划线，提交后的着色不能改变文字、选区或触发保存。检查切文件、切回旧稿、查找与跳行，超预算时回退纯文本而不截断。任何设备表现、帧率、保存回读和输入法兼容性均需另有记录；不沿用旧包验收结果。
