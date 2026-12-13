# 天玄 IDE 预览 APK 云端构建回执

- 构建源提交：a2a50c66750283a10e0cba3739885bec6ba24db6。发行迁移基线是 v0.46.0 / 4fd6a503b33ec1888824957bfdbbd71735716024。
- 文件 TianXuan-IDE-Preview-0.1.0-arm64.apk，17,647,366 字节，SHA-256 e1f1ead6a795af0a51b41dce8722f4d2bc21b47ec917940024a2269303aa1874。
- 包名 top.wkbin.tianxuan.rewrite，0.1.0（versionCode 1），arm64-v8a，min API 29 / target API 37。声明且使用一项应用自身的非导出动态接收器权限，不请求 INTERNET 和系统 Root 权限。与已有正式、debug 包 ID 不同。
- APK v2 签名验证通过。证书为 Android Debug 测试签名，证书 SHA-256 82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250。这不是正式发行证书。
- 云端拆分: 已审定依赖先装入离线镜像，Flutter AOT 在隔离网络先装出；Gradle 在只有回环的网络环境聚合固定 AOT（Flutter 代码与资源）和 Rust ARM64 库，未重复运行 AOT 任务。JDK 21.0.13.1+2、Gradle 9.5.0、Flutter 3.50.3 / Dart 3.14.3、Android SDK 37.1 / NDK 30.0.15729638。Android assembleRelease、R8、lintVital 完成。未向外部模型服务发送内容。
- 独立复核：最终 APK 的 SHA-256、证书、包名/SDK/ABI、ZIP 16 KiB 对齐、三份 ARM64 ELF（libapp、libflutter、Rust bridge）加载段静态检查均通过。静态对齐不等于在 16 KiB 真机上运行过。
- 范围：隔离示例里的 IDE 浏览、编辑、版本检查、保存，与一段 Rust 状态策略桥接。没有正式工作区、模型、完整 PTY、RootFS、Git 和 WebChat 接线。此记录未证明安装或平板运行；真机回执单独记录。
