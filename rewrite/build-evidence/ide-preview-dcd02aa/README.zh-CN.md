# 0.1.5 平板 IDE 预览：云端离线构建与验收边界

本包是 v0.46.0 基线上的独立 IDE 预览。冻结源码 `dcd02aa81b62c27e18b6c8481f6bd4b52a484100`。本次新增当前草稿内的字面查找、前后切换与高亮，显示逻辑行号和跳行；未接入真实项目、WebChat、Root/chroot、PRoot、PTY 或模型服务。**以下是离线测试和已签名 APK 的记录，不是平板上的新操作。**

## APK 身份

- `app-release.apk`，17,975,050 字节，SHA-256 `8707b88fdbd4e7857af8cea4c42da232a8ee51230c0f6040ad1d898d9348e5b1`。两处输出逐字节相同。独立包 `top.wkbin.tianxuan.rewrite`，0.1.5（6），arm64-v8a，minSdk 29、targetSdk 37、compileSdk 37.1（minor 来自构建配置）。入口 FlutterActivity。allowBackup=false，未声明 debuggable 或 INTERNET，唯一使用的权限是包内动态接收器签名权限。
- [APK 核验](apk-checks.json)：Build Tools 37.0.0 的 `apksigner verify --verbose --print-certs` 通过，v2 单签名，预览证书 SHA-256 `82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250`。复用独立 Android Debug 预览身份，不提交密钥。没有验证正式更新或新包实际安装。
- `zipalign -c -P 16 4`、ZIP 条目唯一性和 CRC 通过。核对所有 8 项 Flutter 资源、3 个 ARM64 动态库。原始库与 AGP 合并输入逐字节一致；另行执行同 NDK 的 llvm-strip --strip-unneeded，结果等于 AGP 剥离结果和 APK 成员。核对 ELF64 AArch64、各 LOAD 段边界、文件偏移与虚拟地址同余及至少 16 KiB 的二次幂对齐；Rust 保留两项既定策略导出。未在 16 KiB 真机运行。
- [与 0.1.4 对照](apk-delta.json)：先核准[上一包](../ide-preview-11eac7c/README.zh-CN.md)的整包摘要和预览签名，再按 [64 个解压条目](apk-entries.sha256) 的精确路径和 SHA-256 比较。无增删，62 项相同；仅 AndroidManifest.xml 与 lib/arm64-v8a/libapp.so 改变。编译清单的 aapt2 文本差异仅版本名、版本号。Rust 输入字节与上一轮有别，去符号后包内字节相同。

## 从两次源码核对到组包

1. [输入检查](input-check.json)在隔离环境对照本地固定 Git 对象，禁止按需下载。仅接受四棵产品树：[125 项源码](source.sha256)，共 1,503,391 字节，清单 SHA-256 `d3d33cc47d6a89d2f7d6a9daefc62131e74666d79fe8240f9d53fa9d1e9fc3da`。UI 68 项逐文件匹配 `46e338dd21976bee1b270bd7c69d202c9e6a2440`，应用 45 项，Rust agent-core 9 项，android-bridge 3 项。对照 0.1.4，仅 UI 16 项、应用版本行及一份新说明改变。应用 lib/test/diagnostics 与 0.1.4 及 `b124a5e4edc4087cf4c309ad48b5c3b2664bdcaa` 相同；Android 配置、Rust 和应用锁文件不变。
2. 首次导出按 Git blob 前缀、长度、模式和 SHA-256 校验。按 0.1.5 的固定提交、变更集合与摘要独立适配 [0.1.4 输入门](../../tests/preview-inputs/README.zh-CN.md) 的本地副本，二次核对输出逐字节相同；旧 0.1.4 控制组返回演练状态，已生成产物的目录被拒绝。旧输入门没有修改，不能直接放行新版。输入门内的 testsExecuted/apkBuilt/deviceVerified=false 仅描述预检时点。
3. 分开使用洁净源、应用测试和 AOT、独立 UI 测试、Gradle 打包四份副本。使用 [1,206 项 AOT 输入](aot-inputs.sha256) 核实项目侧 20 个 Dart 库文件及应用 pubspec，另 697 个 Flutter SDK、488 个包缓存输入与上一轮一致。编译器记录不是所有文件系统访问记录。四个新增项目输入是 file_matches.dart、in_file_search.dart、line_navigation.dart 和 source_lines.dart。
4. [11 项预置输入](staged-inputs.sha256)为 9 个 AOT 声明输出、.last_build_id 及 1 个独立 Rust ARM64 库。重新生成、复制并按摘要复验，AOT 放入 tablet_app/build/app/intermediates/flutter/release，Rust 放入 Android 主源集 arm64-v8a。相对上一版只有 .last_build_id、app.so 和 Rust 原始库改变。[共用依赖清单](reused-inputs.sha256)对应 1,095 个 Maven 文件、7 份工具归档、15 项 SDK 信息和 40 个 Flutter Gradle 输入，已逐项复验。
5. [Gradle 任务记录](final-tasks.txt)：1m 9s，64 个可执行任务全部执行。包含 R8、资源优化、lintVital、原生库和签名，另有 NO-SOURCE、SKIPPED 或 UP-TO-DATE 标记。其他 ABI 未打包。仍有 Kotlin/AGP 兼容开关与旧 Variant API 弃用警告。另有构建机缺少 platform-tools 的提示。任务数不能换算成测试数。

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
- 两次静态分析均无问题。[逐项记录](test-results.tsv) 中 23 个测试文件、190 项全通过：应用 30、独立 U+FEFF 与同实例旧句柄诊断 2、UI 158。核对加载文件、递增计数、名称和终态，相对 0.1.4 的 148 项按套件/文件/测试名全部保留。新增 42 项：file_matches 5、in_file_search 10、in_file_search_state 3、lf_coordinates 5、line_navigation 10、line_navigation_state 5、source_lines 4。

## 真机仍待验证

只在同包、同版本和整包摘要匹配后使用隔离示例。熄屏、锁屏、其他应用前台、目标或焦点不明即停。区分 Ctrl/Cmd+P 的文件名筛选、Ctrl/Cmd+F 的当前草稿查找和 Ctrl/Cmd+G 的逻辑行跳转。分别核对未保存改动、中文及 emoji、前后循环、LF 与 CRLF、孤立 CR、末尾空行、软折行和切换文件后的过期选择。查找和跳行不应改变正文或触发保存。仍需核对保存后关闭重开实际回读；示例计数不代表授权。此前版本的设备结果不继承。
