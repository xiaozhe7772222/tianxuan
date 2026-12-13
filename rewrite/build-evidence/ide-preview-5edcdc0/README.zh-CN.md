# 0.1.3 平板 IDE 预览：云端组包与升级前核验

**仅构建回执，不是平板运行结果。** 迁移基准为 v0.46.0，候选源为 `5edcdc0e342a4a1d804b4ac64fcf599199ae45df`。本次集成 UI-9 的键盘打开、焦点归还和提示，并修复隔离示例的开头 U+FEFF 及同一实例 A→B→A 旧句柄问题。未注入宿主检测报告；不请求 root、不运行 chroot，也未提供生产工作区、联网模型或完整 PTY。不是跨进程原子写入、重启持久化或外部工程数据安全的证明。

- 产物 `app-release.apk`，17,843,978 字节，SHA-256 `f2218fa0302fbb269cc9fd64700ff67efd195ff2a7746ebb13508f4bf99c53ed`。Gradle 和 Flutter 输出副本逐字节相同。
- 独立包 `top.wkbin.tianxuan.rewrite`，0.1.3 / versionCode 4，ARM64，minSdk 29、targetSdk 37、compileSdk 37.1。入口为 FlutterActivity，未声明 INTERNET，只使用包内动态接收器的签名权限；allowBackup=false，未声明 debuggable。
- `apksigner verify --verbose --print-certs`：APK v2，一个 Android Debug 测试签名，证书 SHA-256 为 `82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250`。与 0.1.2 预览相同，不是正式签名。签名仅在原私有位置复用，未提交或传输私钥。即使安装系统拒绝升级，也不要以卸载或清理数据代替验证。
- `zipalign -c -P 16 4`、ZIP 唯一性和 CRC 均通过。8 项 Flutter 资源和 3 个 ARM64 库逐一检查，见 [apk-checks.json](apk-checks.json)。每个库的原始输入等于合并中间产物；独立执行相同 NDK 的 `llvm-strip --strip-unneeded` 后，结果与 AGP 去符号结果及 APK 内相应条目逐字节相同。LOAD 段逐项检查边界、地址与文件偏移余数以及不低于 16 KiB 的对齐，Rust 两项预定导出均保留。静态通过不代表已在 16 KiB 设备运行。

## 从固定输入到成品

1. [source.sha256](source.sha256) 是上述提交的 tablet_app、flutter/tianxuan_flutter_ui、rust/agent-core、rust/android-bridge 下全部 105 个追踪文件；分别核对 Git blob ID、blob 内容、隔离副本字节。只在新的隔离目录打包。未改构建脚本、清单或业务源。
2. [staged-inputs.sha256](staged-inputs.sha256) 覆盖同提交离线准备的全部 10 个 AOT 文件和 1 个 Rust ARM64 库。AOT 完整复制到 `tablet_app/build/app/intermediates/flutter/release/`，Rust 复制到 `tablet_app/android/app/src/main/jniLibs/arm64-v8a/`。两项固定输入哈希、全目录内容和最终打包字节分别核验。
3. 本轮在已有的自建 Gradle 用户目录复用 9.5.0 API 和转换缓存，无用户初始化脚本和用户级 gradle.properties。生成的 gradle-api-9.5.0.jar 与 0.1.2 那一轮独立生成的副本字节相同。Flutter Gradle 插件副本、项目和输出目录都是新建，禁止复用构建任务输出缓存。独立复核本地 Maven 镜像的 1,095 个文件、7 份工具归档、15 项 SDK 信息、40 个 Flutter Gradle 插件输入。与[最初的工具链回执](../ide-preview-a2a50c6/README.zh-CN.md)共用的清单列在 [reused-inputs.sha256](reused-inputs.sha256)，可在本目录执行 `sha256sum -c reused-inputs.sha256`。没有重新联网运行 Gradle 或 Flutter。
4. `local.properties` 仅含隔离 SDK 路径、Flutter 插件目录、`flutter.versionCode=4`、`flutter.versionName=0.1.3`。Gradle 9.5.0、Temurin 21.0.13.1+2、Android 37.1、Build Tools 36.0.0、AGP 9.3.1、NDK 30.0.15729638、CMake 3.22.1、Flutter 3.50.3、Dart 3.14.3。独立复验工具使用 Build Tools 37.0.0。
5. 复用原设置的私有 HOME 和签名目录（目录 0700，密钥 0600），清空外部环境，使用本地文件镜像、仅有回环的网络命名空间，并设置 `--offline --no-build-cache --no-scan --no-daemon --no-watch-fs --max-workers=2`、禁止 JDK 下载、Kotlin in-process。仅排除已单独生成并核验的 AOT 对应任务，调用 `-Ptarget-platform=android-arm64 -x :app:compileFlutterBuildRelease :app:assembleRelease`。该排除项只适用于完整且哈希相符的预置 AOT。
6. [final-tasks.txt](final-tasks.txt) 表明 Gradle 在 1 分 16 秒内执行 64 个可执行任务，R8、资源收缩、lintVital、原生库和签名流程成功。这不是 64 项设备测试。仍有旧 Variant API 与 Kotlin/AGP 兼容选项弃用、构建机无 platform-tools 等警告；无其他 ABI 的原生库，不是通用包。

## 单独编译阶段

Flutter 框架 `493b58a7f990b9f69491a0116208c713946ece77`，引擎 `95122026668d749d712dbdb069255e7385e5029f`。Rust 1.85.1，Node 24.24.0。以下是各阶段的有效参数（路径用变量替代），不是联网下载或单条复现命令。使用独立 HOME、临时目录和已准备的 PUB_CACHE；运行 Dart、Flutter、Node 和 Gradle 前分别核实独立网络命名空间只有回环设备。Flutter 使用固定 SDK 自带的 flutter_tools.snapshot，禁用统计和版本检查。先在 tablet_app 执行：

```sh
dart --suppress-analytics pub get --offline --enforce-lockfile
# CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER 指向 NDK 的 aarch64-linux-android29-clang。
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

- Dart 静态检查无问题，候选应用常规测试通过 25/25，原独立诊断通过 2/2。Node 脚本以 `cargo build --locked --offline --release --target aarch64-linux-android` 编译原生库，另指定独立 target-dir。所有编译结束后再次核查 105 个源文件和锁文件没有变化。
- [aot-inputs.sha256](aot-inputs.sha256) 逐项记录本次编译器列出的 1,200 个不同输入文件，用 `source/` 表示源快照（15 个，含应用和 UI 的全部 14 个 Dart 库文件与应用 pubspec.yaml）、`flutter-sdk/` 表示 SDK 根目录（697 个输入）、`pub-cache/` 表示离线缓存（488 个输入）。已检查包含 UI-9 的 ide_shell.dart、workspace_views.dart 和两项修复的 fixture_workspace.dart。仅记录工具报告的文件，不把它当作全部编译进程或设备运行行为的证明。
- AOT 输出报告共 9 项，加上独立的 .last_build_id 为 10 个目录文件；其中 8 个资源文件进入 APK，ARM64 app.so 经 AGP 处理后进入 APK，.last_build_id 不打包。APK 条目各自的摘要以 [apk-entries.sha256](apk-entries.sha256) 为准。

## UI 包独立复测

[test-results.tsv](test-results.tsv) 是本轮三个测试命令的逐项回执：11 个测试源文件中的 25 项应用常规测试、2 项单独诊断和 75 项 UI 测试。按离线运行日志验证各自的递增通过数、最终成功标记和测试文件路径集合，去掉机器目录与计时信息，保留完整测试名称。102 项通过不代表 102 个互不重叠的功能或真机覆盖。

另取上述提交的 52 个 UI 包追踪文件，在单独目录以应用的 pubspec.lock 作为初始版本约束。UI 包不跟踪锁文件；在此副本执行 `dart pub get --offline` 只移除了不需要的 flutter_lints、lints，复核其他 29 个依赖的包根路径均与应用锁定解析一致，生成的 UI 锁文件 SHA-256 为 `7297de7a38ae38abe14bdfc091c4ada0d0b0e7741aba615c4af4bfebd97f7779`。运行 `flutter --suppress-analytics --no-version-check test --no-pub --concurrency=1 --reporter expanded test` 后全部 75 项通过，其中 ide_input_test.dart 的 10 项计在总数内；`dart analyze --fatal-infos lib test tool` 无问题。复核 52 项源码与文档未变。上述皆为离线组件、模拟输入或隔离文件检查，不等于实体键盘、Android IME、TalkBack 或平板验收。

## 与 0.1.2 对照

旧 APK 与旧回执再次复核，哈希未变。两代 APK 体积恰好相同，不能用总字节数确认版本，需比较 SHA-256、签名及包版本。按[完整条目清单](apk-entries.sha256)逐个核对两包的全部 64 项，62 项相同，未增删条目；仅 `lib/arm64-v8a/libapp.so` 和 `AndroidManifest.xml` 不同。aapt2 解码清单逐行比对，差异只涉及 versionCode、versionName。详见 [apk-delta.json](apk-delta.json)。Rust 构建输入库 SHA-256 不同，但剥离调试符号后 APK 内 Rust 库一致；不据此推断其他未验证行为。覆盖安装、版本检查、首启、IDE 和旋转等设备行为必须另行验收。
