# 0.1.4 平板 IDE 预览：云端构建与离线核验

**属于云端构建和组件测试，不是真机回执。** 基线 v0.46.0，冻结源码 `11eac7c44c15273806a609ec3ec5b0b831b3bcef`。本轮合入 UI-10 至 UI-13、临时示例文件的已完成打开/修改保存次数。没有接入生产工作区、宿主运行时检测、Root/chroot、联网模型或完整终端。

## 成品身份

- `app-release.apk`，17,909,514 字节，SHA-256 `2dcd7a98447006722e3127da622a544819340284a03639c359d5e8df85e2b094`。Gradle 与 Flutter 输出副本逐字节相同。
- 独立包 `top.wkbin.tianxuan.rewrite`，0.1.4（5），arm64-v8a，minSdk 29、targetSdk 37、compileSdk 37.1。启动入口 FlutterActivity。未声明 INTERNET，只有包内动态接收器的签名权限；allowBackup=false，未声明 debuggable。
- Build Tools 37.0.0：`apksigner verify --verbose --print-certs` 通过，v2 单个 Android Debug 预览证书，SHA-256 `82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250`。同预览签名，不是正式签名。未复制或提交私钥。不能据此声称实际升级成功。
- [APK 核验](apk-checks.json)：`zipalign -c -P 16 4`、ZIP 唯一性及 CRC 通过。逐个对比 8 项 Flutter 资源和 3 个 ARM64 动态库。库的原始输入等于合并中间产物；独立执行同 NDK 的 `llvm-strip --strip-unneeded` 后，结果等于 AGP 去符号结果和包内条目。逐段核对 ELF64 AArch64、LOAD 文件范围、对齐值为不低于 16 KiB 的二次幂及文件偏移与虚拟地址同余。Rust 桥的两项预定导出均保留。未在 16 KiB 真机运行。
- [版本差异](apk-delta.json)：对照 [0.1.3](../ide-preview-5edcdc0/README.zh-CN.md) 的已签名原件及其摘要，按路径核对 [64 个解压条目](apk-entries.sha256)。无增删，62 项相同。仅 AndroidManifest.xml 和 ARM64 libapp.so 改变；aapt2 的清单文本差异只有版本号、版本名。Rust 输入摘要有变化，去符号后的包内字节相同。

## 从独立审阅到组包

1. [输入门](input-check.json) 只记录生成文件出现**之前**的状态，三项 `false` 表示该检查器不执行测试、不构建、不验设备。它不能覆盖本目录后续的实跑记录。UI 审阅 `9e9f6da684475dbebb7b221afb9b036cc2857c29`，临时示例审阅 `b124a5e4edc4087cf4c309ad48b5c3b2664bdcaa`。逐个对照 UI 全树、应用 lib/test/diagnostics 与各自审阅提交。对照 0.1.3 的 Android 配置、锁文件、Rust 源码等受保护文件；应用 pubspec 只改版本行。
2. [源码清单](source.sha256) 共 113 个 Git 跟踪文件：tablet_app 44、flutter/tianxuan_flutter_ui 57、rust/agent-core 9、rust/android-bridge 3。按 Git 对象和执行位核对洁净副本，拒绝额外文件和链接；源码清单 SHA-256 `8ce2048493a38a57657e27500416b648c04ca91b47759b4a489f8db4f85cd48e`。应用编译、UI 测试、Gradle 组包分别用独立目录，结束后再验追踪文件。
3. [AOT 输入](aot-inputs.sha256) 记录编译器报告的 1,202 个不同文件：源码侧 17（应用及 UI 的全部 16 个 Dart 库文件和应用 pubspec）、Flutter SDK 697、离线包缓存 488。后两组和 0.1.3 逐项相同；明确包括新增 fixture_evidence.dart、save_prompt.dart 及两处接线文件。该清单不是所有编译进程访问记录。
4. [组包输入](staged-inputs.sha256)：9 个声明的 AOT 输出加 .last_build_id，以及 1 个独立编译的 ARM64 Rust 桥。AOT 完整复制到 `tablet_app/build/app/intermediates/flutter/release/`，Rust 复制到 `tablet_app/android/app/src/main/jniLibs/arm64-v8a/`；逐项复验，不复用旧版 AOT。
5. 复核 1,095 个本地 Maven 文件、7 个工具归档、15 项 SDK 信息、40 个 Flutter Gradle 插件输入。共用清单见 [reused-inputs.sha256](reused-inputs.sha256)。复用自建 Gradle 9.5.0 的 API 和转换缓存，gradle-api 文件与另一独立副本相同；无用户初始化脚本或用户级 gradle.properties。插件、项目和输出目录均新建。签名目录 0700，预览密钥 0600。local.properties 仅指向隔离 Android SDK、Flutter 插件副本和对应版本名、版本号。
6. [任务回执](final-tasks.txt)：Gradle 用时 1 分 14 秒，64 个可执行任务全部执行。包含 R8、资源收缩、lintVital、原生库和签名。另有 NO-SOURCE、SKIPPED 和 UP-TO-DATE 标记，不能把任务数当测试数。仍有 Kotlin/AGP 兼容开关和旧 Variant API 弃用警告、构建机无 platform-tools 提示。本包不包含其他 ABI 的原生库。

## 离线测试与编译

工具版本：Flutter 3.50.3（框架 493b58a7f990b9f69491a0116208c713946ece77，引擎 95122026668d749d712dbdb069255e7385e5029f）、Dart 3.14.3、Rust 1.85.1、Node 24.24.0、Temurin 21.0.13.1+2、Gradle 9.5.0、AGP 9.3.1、Android 37.1、Build Tools 36.0.0、NDK 30.0.15729638、CMake 3.22.1。清空外部环境、独立 HOME/临时目录，核实独立网络命名空间只有回环设备。Flutter 使用锁定 SDK 的 flutter_tools.snapshot，禁用统计和版本检查。应用阶段有效参数如下，省去环境隔离封装，不能直接用作联网命令：

```sh
dart --suppress-analytics pub get --offline --enforce-lockfile
# 链接器为上述 NDK 的 aarch64-linux-android29-clang。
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

- Rust 脚本用 `cargo build --locked --offline --release --target aarch64-linux-android`，指定独立 target-dir。Gradle 禁止 JDK 下载，使用本地文件镜像、Kotlin in-process、`--offline --no-build-cache --no-scan --no-daemon --no-watch-fs --max-workers=2`。在完成全部预置输入核验后，以 `-Ptarget-platform=android-arm64 -x :app:compileFlutterBuildRelease :app:assembleRelease` 组包。仅排除已经独立完成的 AOT 编译，不跳过 lint。
- UI 的 57 个文件另取同一冻结源。将应用锁文件作为初始约束，在此副本运行 `dart pub get --offline`，只移除 flutter_lints、lints；其余 29 个共有依赖的路径及语言配置一致。UI 生成锁文件 SHA-256 `7297de7a38ae38abe14bdfc091c4ada0d0b0e7741aba615c4af4bfebd97f7779`。运行 `dart analyze --fatal-infos lib test tool` 及同参数 Flutter test。
- 两次静态分析均无问题。[逐项测试](test-results.tsv) 覆盖 16 个测试文件，应用 30/30、独立 U+FEFF 与同实例旧句柄诊断 2/2、UI 116/116。根据递增计数、加载文件、测试名和终态逐行复核，148 条均通过。按套件、文件、测试名比对，0.1.3 的 102 条均保留，新增 46 条：UI-10 的 9、UI-11 的 9、UI-12 的 10、UI-13 的 13、示例计数的 5。不能换算成真机覆盖率。

## 下一步真机观察

只对同包名、同版本、同整包摘要和同预览签名的隔离示例留证。息屏、锁屏、焦点转移、目标不唯一或进程变化时停止，不点击其他应用。计数初始应为打开 0、保存修改 0；首次成功打开后为 1/0，复用标签与未修改保存不累加，实际保存不同文本后为 1/1，关签重开并核对全文后为 2/1。计数不替代全文回读，不代表授权；面板仍应明确未收到宿主检测结果。旧确认、短窗、滚动、输入法和物理键盘需另行真机验证，不继承旧版数据。
