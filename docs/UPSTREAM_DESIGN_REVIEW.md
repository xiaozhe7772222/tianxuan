# 天玄第一轮上游设计对照

基线：天玄 `caad40090a4f2c2edbe54e6eaae60a3dd1de7d21`（v0.36.4）。这是保留现有 Android 工程的增强，不是重建星桥，不改变天玄既有 PRoot、应用数据或默认权限。记录的是上游设计参考；验收以本工程的补丁、编译、测试及独立安装为准。

| 固定源码 | 读过的实现入口 | 可落到天玄的设计 |
| --- | --- | --- |
| [Operit2 2e09e63](https://github.com/AAswordman/Operit2/tree/2e09e63497e2d86964e77a6b4e2189f8a2eaced9) | Rust 持久化与运行时的 [ChatExecutionLease](https://github.com/AAswordman/Operit2/blob/2e09e63497e2d86964e77a6b4e2189f8a2eaced9/core/crates/persistence/store/src/ChatExecutionLease.rs) 和 [RuntimeHostInteractionService](https://github.com/AAswordman/Operit2/blob/2e09e63497e2d86964e77a6b4e2189f8a2eaced9/core/crates/runtime/application/src/services/RuntimeHostInteractionService.rs) | 把一次运行动作和审批关联，拒绝旧回调改写当前事务。保留天玄的授权粒度。 |
| [DSHA cf2a6a9](https://github.com/DSH-APP/DSHA/tree/cf2a6a9ca4230ca190afcb439cb2b26e18259c32) | [运行代次](https://github.com/DSH-APP/DSHA/blob/cf2a6a9ca4230ca190afcb439cb2b26e18259c32/app/src/main/java/com/deepseekharness/app/util/WebLifecycle.java)、[会话恢复](https://github.com/DSH-APP/DSHA/blob/cf2a6a9ca4230ca190afcb439cb2b26e18259c32/app/src/main/java/com/deepseekharness/app/core/WebSessionRecovery.java) | 停止与恢复分开，旧代次不能重新激活。移动端把阅读历史和跟随最新明确分开；保留原生 Compose。 |
| [太墟 v1.18.0 / 50bccfe](https://github.com/taixu-lab/taixu/tree/50bccfee5db6fda36a4547e7fea3037a788a80ee) | [AppUpdateManager](https://github.com/taixu-lab/taixu/blob/50bccfee5db6fda36a4547e7fea3037a788a80ee/core/network/src/main/java/top/wkbin/taixu/core/network/AppUpdateManager.kt)、[BuildArtifactObserver](https://github.com/taixu-lab/taixu/blob/50bccfee5db6fda36a4547e7fea3037a788a80ee/harness/src/main/java/top/wkbin/taixu/harness/BuildArtifactObserver.kt) | APK 有独立的下载、校验与交付状态；不把文件存在当成构建或安装成功。 |

几套仓库分别使用 AGPL-3.0、MIT、GPL-3.0 等许可证，不把“开源”当成可以直接合并或重打包的许可。本轮的补丁在天玄原有 Kotlin/Compose 模块里独立实现，不打包上游运行时二进制，也不引入新的系统控制、网络扫描、宿主权限或自动安装授权。

后续优先验证：终端按项目与发行版隔离；构建前后产物指纹、日志和可取消任务统一显示；按当前实际需要评估可选 ACP 入口。每轮先做一个可独立验收的改动，不无条件替换天玄的 Agent 和运行环境。

## 审查范围与验收边界

已取得四个固定版本的完整工作树（浅克隆，不含完整历史），对 Git 跟踪树盘点：Operit2 7,851 项、DSHA 6,910 项、太墟 4,910 项、天玄 1,618 项。按模块追踪此次相关的生产调用链与测试，不把目录盘点当成每个模块的逐行审计，不执行上游项目脚本来确认其功能。

发布须分开验证三件事：

1. 源码的模块边界、构建与回归测试；
2. 供试装的 TianXuanDev 预览包（独立包名；不覆盖正式版）；
3. 正式包的清单身份、VersionCode、签名及批准的签名证书。仅有 SHA-256 下载摘要不能证明 APK 的 Android 签名有效。

正式 GitHub 发布必须由可访问本仓库写权限的维护者走既有 Actions 流程，不使用预览签名。正式工作流读取已批准的公开证书 SHA-256 仓库变量 `TIANXUAN_RELEASE_CERT_SHA256`，原有签名私钥仍由仓库 Secrets 管理。不要将签名私钥、密码或 GitHub 令牌写进源码、聊天或构建产物。设备兼容性还需实机核验，尤其是使用 16 KiB 内存页的 ARM64 设备。
