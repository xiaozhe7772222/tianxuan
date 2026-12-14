# 0.1.1 平板 IDE 预览 APK 回执

- 源码：895827d5e097f2a771037740a4d1eb7b21cdd9a3；以 v0.46.0 为迁移对照。
- 包：top.wkbin.tianxuan.rewrite，0.1.1（versionCode 2），ARM64。17,843,974 字节；SHA-256 77d786f626e942f87f51b84739dbfcdd0f819db5d70a71ab201f7269a1f99747。
- 同 0.1.0 的 v2 预览证书，证书 SHA-256 82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250；不是正式天玄签名。
- 云端独立编译并核对 Flutter AOT 与 Rust ARM64 输入。全新离线 Gradle 缓存完成 64 项任务，含 R8、lintVital、签名；没有接触真实模型端点。根代理独立验证 APK 摘要、签名、包名和版本、ARM64、ZIP 16 KiB 对齐和三个 ELF 原生条目。对齐证据不是 16 KiB 实机证据。
- 此版新增快速打开文件、草稿对比、换行和双指缩放，另有桌面键盘和小屏/IME 的组件测试。此回执仅为封装与静态结果；上一版的平板回执不自动外推。仍不是全模块移植、完整终端、原工作区升级或 Root/chroot 验收。
