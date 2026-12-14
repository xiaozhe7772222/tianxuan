# 天玄平板迁移预览

这是独立安装 ID 的集成预览，不是对 v0.46.0 正式包的替代。只绑定应用私有示例，不读旧天玄数据，不含联网模型、生产终端、代码签名或更新逻辑。本候选使用独立的应用私有文件目录。保存后的示例文件应在重启进程后保留；未保存的草稿不在此范围。没有平板测试回执时不得标为“已验收”。

- Flutter 3.50.3 / Dart 3.14.3，Node 24+，Rust 1.85.1，JDK 21，Android SDK 37.1。
- Rust Android target: aarch64-linux-android，NDK 30.0.15729638，环境变量 CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER 指向 API 29 工具。
- 在此目录运行 node tool/stage-native.mjs 后才执行 APK 构建；库不进 Git。
- 已运行 Dart 静态分析、隔离目录两项测试和 Flutter AOT；AOT 不等于 APK。Gradle Android 插件依赖必须先从受信仓库填入缓存，不能为解决缺失依赖开启无关统计联网。
