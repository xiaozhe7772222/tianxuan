# 平板预览：离线 Android 组包回执

对应 Git 提交 `a2a50c66750283a10e0cba3739885bec6ba24db6`。本回执只覆盖此提交生成的独立 ARM64 预览，不代表已验收平板、已移植全部模块或可替代正式版。不是线上签名或上架包。未通过任何设备、root 或 chroot 构建或验收。

## 已验证

- 文件 `app-release.apk`，17,647,366 字节，SHA-256 `e1f1ead6a795af0a51b41dce8722f4d2bc21b47ec917940024a2269303aa1874`。Gradle APK 与 Flutter 输出副本逐字节相同。
- 包名 `top.wkbin.tianxuan.rewrite`，版本 `0.1.0+1`，minSdk 29，targetSdk 37，compileSdk 37.1，唯一 ABI `arm64-v8a`。入口 `io.flutter.embedding.android.FlutterActivity`。APK 只声明本包的动态接收器内部权限，不声明 INTERNET。构建类型 release，签名为 Android Debug；不是 debuggable 变体。
- Android Build Tools 37.0.0 的 `apksigner verify --verbose --print-certs` 通过，v2 一个签名，证书 SHA-256 `82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250`。签名密钥未包含在回执内。不同测试密钥生成的 APK 不能直接覆盖安装；请勿因此卸载或清除原有用户数据。
- `zipalign -c -P 16 4`、64 个 ZIP 条目的唯一性和 CRC 完整性均通过。8 个 Flutter 资源的路径集合、内容全部与固定 AOT 输出相同。3 个库均为 64 位小端 AArch64。
- 对所有 3 个输入库逐一检查：输入字节 = AGP 合并输入；独立执行 NDK `llvm-strip --strip-unneeded -o - INPUT.so` 的输出 = AGP 去调试符号产物 = APK 中的完整库字节。所有 PT_LOAD 逐段检查文件范围、地址与偏移余数、对齐不低于 16 KiB。Rust 的两个预定动态导出均在。输入与成品哈希不同是剥离调试符号的结果，见 [apk-checks.json](apk-checks.json)。
- `assembleRelease` 成功，64 个可执行任务中执行 22 个、42 个最新。R8、资源收缩、lintVital、签名验证均在任务图内，未跳过。保留最后一次任务状态：[final-tasks.txt](final-tasks.txt)。这些是增量构建状态，不是 64 项自动化测试。

## 源码外的构建设置

1. 使用固定版本 Flutter 3.50.3（框架 `493b58a7f990b9f69491a0116208c713946ece77`，引擎 `95122026668d749d712dbdb069255e7385e5029f`）和 Dart 3.14.3。Rust 预构建来自同提交、锁定依赖、`aarch64-linux-android`、NDK 的 API 29 链接器。AOT 及 Rust 在独立阶段离线生成；本回执从已校验的产物开始，不是从源代码到 APK 的单条命令。
2. JDK 为 Temurin 21.0.13.1+2 完整版；Gradle 9.5.0 直接使用校验过的本地发行包。AGP 9.3.1、Kotlin Android 2.4.20、Flutter 构建插件所需 Kotlin DSL 6.5.7。Android SDK 平台 37.1 r1；实际 AGP 选择 Build Tools 36.0.0，另保留 37.0.0 用于独立复核；NDK 30.0.15729638、CMake 3.22.1、Ninja 1.10.2。平台、NDK、Build Tools 37 的本地 package.xml 由官方 repository2-3.xml 的同坐标 type-details、revision、display-name、uses-license 和许可原文转换而来，未更改 API 或版本号，未自动同意许可。36.0.0 的本地元数据由 SDK 工具识别生成。NDK 程序目录指向同一已校验的工具链副本。
3. 仅为公有依赖元数据和归档执行独立 HTTPS 取件，不向构建工具提供网络。公开仓库为 Maven Central、Android Maven、Flutter 引擎存储和 Gradle Plugin Portal。打包时用本地文件 Maven 镜像和 `--offline`，Gradle 启动在独立网络命名空间中，检查仅有 lo 接口后才打开本地回环。清空原环境并指定私有 HOME、Gradle 缓存、Android 用户目录和 JDK；禁用扫描及工具链在线下载，限制两个 worker。未运行联网的 Flutter 或 Gradle。
4. 将固定项目的 tablet_app 作为独立 `$WORK/app`；保留其相对引用的 Flutter UI 源码。只从同一 Flutter SDK 复制 Gradle 插件和引擎标记。app/android/local.properties 仅含 `sdk.dir=$WORK/android-sdk`、`flutter.sdk=$WORK/flutter`、`flutter.versionCode=1`、`flutter.versionName=0.1.0`（路径展开为绝对路径）。Gradle 构建脚本、清单和资源未修改。
5. 将完整 `aot/` 内容复制到 `app/build/app/intermediates/flutter/release/`，Rust 产物复制到 `app/android/app/src/main/jniLibs/arm64-v8a/libtianxuan_android_bridge.so`；校验后只排除已有产物的 `:app:compileFlutterBuildRelease`。Flutter 官方资源与 JNI 复制任务仍正常执行。不得在 AOT 缺失、旧版或哈希不符时使用此排除项；不得在预置 AOT 后执行 clean。私有签名目录权限 0700，新文件 umask 077。

## 清单的含义

- [pinned-inputs.sha256](pinned-inputs.sha256)：参与检查的源文件、锁文件、构建脚本、固定 AOT 和 Rust 产物。相对路径基于预览工件目录，不是整个上游仓库的路径统计。
- [mirror.sha256.tsv](mirror.sha256.tsv)：本地镜像全量 1,095 个文件（510 POM、157 module、379 JAR、49 AAR），逐个检验 SHA-256 及大小，列顺序为 SHA-256、字节数、公开来源定位符。包括解析过程预取的版本，不代表 APK 引入了 1,095 个依赖。Gradle Kotlin DSL 的 4 个文件从已备公有镜像按字节核对，URL 为标准定位符。Flutter 嵌入和引擎归档另核对 CRC32C 与 SDK 内全部对应的 454 个类及 1 个原生库。这里的 SHA-256 是实测归档指纹；未声称每个来源都有独立签名。
- [toolchain.sha256](toolchain.sha256)、[sdk-metadata.sha256](sdk-metadata.sha256)、[flutter-gradle-inputs.sha256](flutter-gradle-inputs.sha256)：工具发行归档、SDK 元数据和实际 Gradle 插件文件。Flutter 插件条目相对于 `packages/flutter_tools/gradle`。
- [apk-entries.sha256](apk-entries.sha256)：APK 全部 ZIP 条目解压后的 SHA-256；APK 签名块不在 ZIP 条目内，仍需单独验证整包哈希及签名。

## 未覆盖和警告

原项目兼容选项 android.newDsl=false、android.builtInKotlin=false 和旧 Variant API 引发弃用警告；不以关闭警告替代修复。构建环境无 platform-tools，未通过该环境连接设备。CMake 配置包含其他 ABI，APK 按要求只打包 ARM64。当前项目无 Android 插件注册源，Java/Kotlin 编译任务为 NO-SOURCE；启动时需核查 GeneratedPluginsRegister 日志，不能仅凭组包成功断言无异常。未做设备启动、旋转、键盘、文件读写、完整旧版功能、联网模型、提权或容器测试。
