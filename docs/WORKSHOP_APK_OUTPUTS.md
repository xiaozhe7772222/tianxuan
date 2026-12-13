# 工坊：一键构建的 APK 来源

对照 [太墟 v1.18.0](https://github.com/taixu-lab/taixu/tree/50bccfee5db6fda36a4547e7fea3037a788a80ee) 与天玄原有的构建入口后，保留天玄的签名设置、脚本和安装通道，改写产物判定，不把递归搜索中修改时间最新的 APK 当成当前产物。

- Android 使用根模块、app 或含 Gradle 构建文件的一级模块下的 `build/outputs/apk/[flavor/]debug|release/`。存在 AGP 的 `output-metadata.json` 时核对 APK 类型、变体、输出文件名和 ABI 过滤；元数据有误时不回退到任意文件名。没有元数据时仅接受带对应 `-debug.apk` 或 `-release.apk` 后缀的常规文件。
- Flutter 使用 `build/app/outputs/flutter-apk/app-…`，区分 Debug、Release。原生、直接 QEMU 和失败后 QEMU 重试保持相同目标；托管 QEMU 脚本遇到未支持目标明确报错。自定义脚本仍收到单个目标参数，但需遵守产物目录及命名规则。
- 每次尝试前记录候选文件 SHA-256。只对本次新增或内容发生变化的唯一目标 APK 自动导出并请求安装。时间戳更新、失败的上一次尝试留下的文件、来源不明确的多变体均不作为选择依据。增量构建完全复用现有 APK 时也会停止自动导出，可清理旧产物后再构建。每次扫描最多 128 个候选、合计 4 GiB。
- 校验和安装使用同一应用私有副本，不再重新打开公用 Download 里的文件发起安装。导出前核对复制流的摘要，取消时清理临时文件。需要额外的缓存空间。SHA-256 比较用于确认构建产物内容，不验证签名者身份；签名、系统版本和安装结果仍由系统判定。

验证重点：`WorkspaceBuildInvocationTest`、`WorkspaceBuildProductsTest`、`BuildGuardAssetTest`、`ApkArtifactVerifierTest` 与 `WorkspaceApkInstallTest`。模拟构建无法代替真实平板上的原生 / QEMU 工具链、系统安装器、ADB 连接、剩余空间以及分区存储验证。
