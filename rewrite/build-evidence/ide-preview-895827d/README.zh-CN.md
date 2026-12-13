# 0.1.1 平板 IDE 预览：云端组包与升级前核验

**仅构建回执，不是平板运行结果。** 迁移基准为 v0.46.0，候选源为 `895827d5e097f2a771037740a4d1eb7b21cdd9a3`。该版本接入本地草稿对比、编辑器缩放、自动换行和快速打开；不含 chroot、生产工作区、联网模型或完整 PTY。

- 产物 `app-release.apk`，17,843,974 字节，SHA-256 `77d786f626e942f87f51b84739dbfcdd0f819db5d70a71ab201f7269a1f99747`。Gradle 和 Flutter 输出副本逐字节相同。
- 独立包 `top.wkbin.tianxuan.rewrite`，0.1.1 / versionCode 2，ARM64，minSdk 29、targetSdk 37、compileSdk 37.1。入口为 FlutterActivity，未声明 INTERNET，只使用包内动态接收器的签名权限；allowBackup=false，未声明 debuggable。
- `apksigner verify --verbose --print-certs`：APK v2，一个 Android Debug 测试签名，证书 SHA-256 为 `82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250`。与 0.1.0 预览相同，不是正式签名。签名仅在原私有位置复用，未提交或传输私钥。即使安装系统拒绝升级，也不要以卸载或清理数据代替验证。
- `zipalign -c -P 16 4`、ZIP 唯一性和 CRC 均通过。8 项 Flutter 资源和 3 个 ARM64 库逐一检查，见 [apk-checks.json](apk-checks.json)。每个库的原始输入等于合并中间产物；独立执行相同 NDK 的 `llvm-strip --strip-unneeded` 后，结果与 AGP 去符号结果及 APK 内相应条目逐字节相同。LOAD 段逐项检查边界、地址与文件偏移余数以及不低于 16 KiB 的对齐，Rust 两项预定导出均保留。静态通过不代表已在 16 KiB 设备运行。

## 从固定输入到成品

1. [source.sha256](source.sha256) 是上述提交的 tablet_app、flutter/tianxuan_flutter_ui、rust/agent-core、rust/android-bridge 下全部 90 个追踪文件；分别核对 Git blob ID、blob 内容、隔离副本字节。只在新的隔离目录打包。未改构建脚本、清单或业务源。
2. [staged-inputs.sha256](staged-inputs.sha256) 覆盖同提交离线准备的全部 10 个 AOT 文件和 1 个 Rust ARM64 库。AOT 完整复制到 `tablet_app/build/app/intermediates/flutter/release/`，Rust 复制到 `tablet_app/android/app/src/main/jniLibs/arm64-v8a/`。两项固定输入哈希、全目录内容和最终打包字节分别核验。
3. 本轮使用全新 Gradle 用户缓存、全新 Flutter Gradle 插件副本和全新输出目录。独立复核本地 Maven 镜像的 1,095 个文件、7 份工具归档、15 项 SDK 信息、40 个 Flutter Gradle 插件输入。与[上一份工具链回执](../ide-preview-a2a50c6/README.zh-CN.md)共用的清单列在 [reused-inputs.sha256](reused-inputs.sha256)，可在本目录执行 `sha256sum -c reused-inputs.sha256`。没有重新联网运行 Gradle 或 Flutter。
4. `local.properties` 仅含隔离 SDK 路径、Flutter 插件目录、`flutter.versionCode=2`、`flutter.versionName=0.1.1`。Gradle 9.5.0、Temurin 21.0.13.1+2、Android 37.1、Build Tools 36.0.0、AGP 9.3.1、NDK 30.0.15729638、CMake 3.22.1、Flutter 3.50.3、Dart 3.14.3。独立复验工具使用 Build Tools 37.0.0。
5. 复用原设置的私有 HOME 和签名目录（目录 0700，密钥 0600），清空外部环境，使用本地文件镜像、仅有回环的网络命名空间，并设置 `--offline --no-scan --no-daemon --no-watch-fs --max-workers=2`、禁止 JDK 下载、Kotlin in-process。仅排除已单独生成并核验的 AOT 对应任务，调用 `-Ptarget-platform=android-arm64 -x :app:compileFlutterBuildRelease :app:assembleRelease`。该排除项只适用于完整且哈希相符的预置 AOT。
6. [final-tasks.txt](final-tasks.txt) 表明 Gradle 64 个可执行任务全部执行，R8、资源收缩、lintVital、原生库和签名流程成功。这不是 64 项设备测试。仍有旧 Variant API 与 Kotlin/AGP 兼容选项弃用、构建机无 platform-tools 等警告；无其他 ABI 的原生库，不是通用包。

## 与 0.1.0 对照

旧 APK 与旧回执再次复核，哈希未变。按[完整条目清单](apk-entries.sha256)逐个核对两包的全部 64 项，62 项相同，未增删条目；仅 `lib/arm64-v8a/libapp.so` 和 `AndroidManifest.xml` 不同。aapt2 解码清单逐行比对，差异只涉及 versionCode、versionName。详见 [apk-delta.json](apk-delta.json)。Rust 构建输入库 SHA-256 不同，但剥离调试符号后 APK 内 Rust 库一致；不据此推断其他未验证行为。覆盖安装、版本检查、首启、IDE 和旋转等设备行为必须另行验收。
