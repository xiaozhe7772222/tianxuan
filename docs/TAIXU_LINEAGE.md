# 天玄与太墟：源码基线及移植边界

核验日期：2026-12-13。以下均为北京时间（UTC+8）。这是源码对照，不是功能验收和发布完成清单。

## 来源

[天玄仓库](https://api.github.com/repos/xiaozhe7772222/tianxuan)创建于 **2026-10-07 03:00:15**。[首个提交 9b208e0](https://github.com/xiaozhe7772222/tianxuan/commit/9b208e0615d51d446ee13f2d94aafbcfc11d3a1e)在 03:03:11 写明了从太墟改包名、路径、星象结构和提示词；[首版构建文件](https://github.com/xiaozhe7772222/tianxuan/blob/9b208e0615d51d446ee13f2d94aafbcfc11d3a1e/app/build.gradle.kts#L9-L10)为 0.20.0（29）。GitHub 标记为独立仓库，根提交没有父提交，不能据此确定原始下载点或参与者身份。

最吻合的基线是 [07158d8a](https://github.com/taixu-lab/taixu/commit/07158d8ada189cfc0a7e22936c7e51d65f1128ad)，即太墟 v0.20.0 发布后、天玄创建前最近的上游主线快照，已包含 #26 的 A2UI 非懒列表及 #27 的对话轮次折叠。天玄首版 1,491 个文件中，能对应上游全部 1,484 个路径，1,441 个内容一致（其中 441 个无需改名即可匹配），43 个有差异，另增 7 个文件，包括星象规则、常量、测试和图标。仅对照 v0.20.0 标签则为 1,430 / 1,482 个文件匹配。

**算法**：从每个固定提交读取 Git 跟踪的 blob，将路径和不含 NUL 的内容内 `tianxuan / tianXuan / TianXuan / Tianxuan / TIANXUAN / 天玄` 分别映射为 `taixu / taiXu / TaiXu / Taixu / TAIXU / 太墟`，按对应路径比较字节（SHA-256）；二进制内容不变，不忽略换行、空白或注释。未发生归一化路径冲突。此法只用于比对，不应对源码做全局替换。

## 跨度和技术栈

[太墟稳定版 v1.18.0](https://github.com/taixu-lab/taixu/releases/tag/v1.18.0) 发布于 2026-12-09 18:11:32，标签解引用和查询时的 main 都是 [50bccfee](https://github.com/taixu-lab/taixu/tree/50bccfee5db6fda36a4547e7fea3037a788a80ee)。从 07158d8a 到该版，新增 601 个可达提交（主线 345 个），Git 默认重命名检测下变动 4,396 个文件。天玄对照点是 [0.37.0 预览版 d8f709d](https://github.com/xiaozhe7772222/tianxuan/tree/d8f709dfee424590d2a9ea4f7df08dc769023d98)。

| 对照项 | 天玄 d8f709d | 太墟 50bccfee |
|---|---|---|
| 跟踪文件 / 显式 Gradle 子项目 | 1,635 / 32 | 4,910 / 40 |
| Kotlin / Gradle | 2.4.20 / 9.7.0 | 2.4.21 / 9.8.1 |
| AGP / KSP / Compose BOM | 9.4.1 / 2.3.11 / 2026.09.00 | 相同 |
| 仅在一侧独立声明的模块 | 知识库、预览 | 文档、Markdown、Bot、Harness Core、插件五模块、Termux 模拟器 |

以两仓的 [天玄版本目录](https://github.com/xiaozhe7772222/tianxuan/blob/d8f709dfee424590d2a9ea4f7df08dc769023d98/gradle/libs.versions.toml) 与 [太墟版本目录](https://github.com/taixu-lab/taixu/blob/50bccfee5db6fda36a4547e7fea3037a788a80ee/gradle/libs.versions.toml)、Gradle wrapper 和 settings.gradle.kts 为准。Android 仍以 Kotlin / Compose 为主，Java 参与终端模拟、C 参与 PTY；上游 Go、Rust 用于特定插件和工具，不代表主应用改写。模块名缺失也不代表功能完全缺失。

三方按路径对照，共 5,093 个不同路径：509 个未变，1 个两边同改，4,182 个仅上游变，186 个仅天玄变，**215 个双方改动不一致**（含删除或移动）。后者中 feature 68、harness 55、runtime 22、app 17、core 16、tools 15、assets 1、其他 21。此为文件层面的审查候选，非 Git 冲突数或功能缺失数。

## 保护项与发布检查

- 保留天玄身份、包名、数据库及配置、更新源、知识库、审批与恢复行为。核对 d8f709d 的 `harness/src/main/assets/prompts` 原 22 个文件、`core/database/src/main/assets/agency_agents` 角色库、`PromptRouter` 的 ASTRONOMY 路由以及运行时最终组装的提示词。上游还增设 `harness/src/main/resources/prompts`，仅比较 assets 不能证明行为一致。
- 两仓 [GPLv3](https://github.com/taixu-lab/taixu/blob/50bccfee5db6fda36a4547e7fea3037a788a80ee/LICENSE#L197-L291) 根许可证一致，保留 Copyright (C) 2026 王克斌、许可文本及已有声明。注明派生来源、修改和日期；提供 APK 对应源码、构建与安装脚本；保留许可入口并逐项核对[第三方组件](https://github.com/taixu-lab/taixu/blob/50bccfee5db6fda36a4547e7fea3037a788a80ee/docs/THIRD_PARTY_LICENSES.md)。
- 两仓 ARM64 的 libtermux.so 内容相同，两段 ELF LOAD 均为 4 KiB 对齐，单独移植上游模拟器不会解决 16 KiB 页兼容性；需重新构建并验证，不以 ZIP 对齐代替 ELF 检查。


## 天玄 0.38.0 的整合策略

本轮在原架构内分模块移植，而非用太墟同名目录覆盖天玄：尤其不能直接替换数据库、Android 清单、提示词和权限策略。两仓 Room 迁移在版本 54 起使用不同结构；天玄保留既有版本 57 和原迁移链。太墟新增的完整 Bot、插件运行时、文档编辑器、远程终端、自动化服务与主题重构不属于此次已移植部分，不能据源码盘点认定功能等同。

语言仍是 Kotlin / Compose，已有兼容 Java 和本地组件保留。编译工具升级至 Kotlin 2.4.21、Gradle 9.8.1；Gradle 下载保留官方 SHA-256 固定值。天玄的 Android SDK 37.1、AGP、KSP、Compose BOM 和 JVM 17 字节码目标不因这次依赖补丁而改变。
