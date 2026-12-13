<p align="center"><img src="https://raw.githubusercontent.com/xiaozhe7772222/tianxuan/v0.46.0/assets/logo/tianxuan-launcher.png" width="104" alt="天玄图标：北斗与弯月" /></p>

# 天玄 · TianXuan

**掌中天玄，七星为枢。**
把 Android 平板变成一张开发桌：对话里看计划和工具回执，终端里看真实进程，工作区里看改动，再决定是否构建和交付。

[下载最新正式版](https://github.com/xiaozhe7772222/tianxuan/releases/latest) · [0.46.0 更新说明](https://github.com/xiaozhe7772222/tianxuan/blob/v0.46.0/docs/releases/v0.46.0.md) · [反馈问题](https://github.com/xiaozhe7772222/tianxuan/issues) · [English](README_EN.md)

**Android 10+ · ARM64 · 基础 Linux 工作区无需 Root**

## 一台平板，三种工作视角

| 入口 | 你能做什么 |
| --- | --- |
| **智枢 · 对话** | 配置自己的模型服务，从读代码、解释改动开始。查看工具调用、审批和每轮结果，不必在黑盒里等。 |
| **天玑 · 终端** | 在本地 ARM64 Linux 中打开 PTY；按发行版与项目区分会话，也能操作同一个工作区。 |
| **智坊 · 项目** | 打开本地目录、导入项目或克隆仓库，在同处看文件、Git 差异与构建日志。改动与交付仍由你确认。 |

北斗七星是天玄给工作入口起的名字。星名用于辨认，任务状态、挂载目录和审批范围用直白文字写清楚。工具连接与能力由实际设置和运行结果决定，不由界面名称或提示词保证。

## 第一次打开

1. **安装。** 从 GitHub 下载 ARM64 正式 APK；发行页同时提供 SHA-256。0.46.0 与 0.45.0 **正式版**同签名，可按正常 Android 升级路径覆盖。更早的旧签名包不一定可覆盖，先备份项目和设置；不是所有预览包都能沿用正式包数据。
2. **准备 Linux。** 在「启程准备」在线下载，或用「导入本地 RootFS」选择可信的 ARM64 发行版归档。界面分别显示连接、下载与解压；文件大小未知时不报百分比。归档与解包后文件都需要存储空间。
3. **选一个项目。** 创建或导入工作区，再打开终端，先核对屏幕上的发行版与项目路径。也可先只用终端，不必配置模型。
4. **按需接 Agent。** 在设置里选择受支持的模型 API 和凭据。先让它只读总结当前项目；确认项目和预期操作后再给工具权限。MCP 按需配置，不用的连接无需启用。

### 已经 Root 或装了 DroidSpaces？

首次启动仍可用自管的 PRoot 下载或导入 ARM64 RootFS。已经有原容器时，可以选择[手动直连现有普通账号终端](https://github.com/xiaozhe7772222/tianxuan/blob/v0.46.0/docs/DROIDSPACES_TERMINAL.md)，不用复制系统，终端从用户选择的原目录开始。它不接原有终端标签，也不会把容器自动挂进文件树、Git、构建或 Agent。没有本机连接条件时，可用[发行版导入](https://github.com/xiaozhe7772222/tianxuan/blob/v0.46.0/docs/ROOTFS_IMPORT.md)建立独立副本。

### 想用自己的资料提问？

在设置的[知识库](https://github.com/xiaozhe7772222/tianxuan/blob/v0.46.0/docs/engineering/v0.43-knowledge.md)选择文本或 Markdown 文件，先在本机检索；要模型回答时，在聊天里显式选择一份文档。打开回答下方的来源卡核对实际片段。私人文档不会默认随普通聊天发送。

选用语义检索时，0.44 会核对向量与当前模型和正文是否匹配。切换模型后，无法确认的旧向量不会再参与比较，本地文字仍可检索；需要时可明确重建向量。

## 状态与权限

- **诊断不回显原文。** 模型列表保留可核对的失败状态；崩溃报告在展示与导出前复核，脱敏失败不写公共目录。

- **项目不可串线。** 发行版、工作区与终端分开标识；目录失效时报错，不静默切到别的项目。
- **进度不重复计数。** 从会话库重读的窗口不再当作新增轮次；待确认和结果未知不冒充普通失败。
- **任务结束不等于成功。** 停止、等待审批、失败和结果待核实分开显示；不同会话的通知不会互相覆盖。
- **记住的是一项授权。** 可记住的批准只适用于原会话、原工作区、同一工具、同一参数和风险级别，不会扩大 Android 系统权限。
- **按需使用设备权限。** 本地 PRoot 不是虚拟机或安全隔离承诺。后台运行受 Android 与厂商省电策略影响；系统权限与设备能力以运行时为准。不要通过它打开不可信归档，也不要把密钥放进工作区。
- **设备兼容性。** 本版未完成实体 DroidSpaces 平板或 16 KiB 内存页设备验证；终端连接条件以设备上的配置为准。已知问题与复现信息见[兼容性说明](https://github.com/xiaozhe7772222/tianxuan/blob/v0.46.0/docs/KNOWN_ISSUES.md)。

## 面向开发者

`app` 装配 Android 宿主与通知；`feature/*` 是 Jetpack Compose 界面；`runtime` 管 Linux、PTY 与目录绑定；`harness` 管模型会话、工具调用、审批和结果；`core/*` 提供模型、数据、网络与存储基础。界面或引擎调整应保持这些边界清楚，不把本地终端、宿主权限和模型授权混在一起。

- **工具链：** Kotlin 2.4.21、Gradle Wrapper 9.8.1、AGP 9.4.1，Android 最低 API 29，目标 API 37；参考正式构建同时配置 JDK 17 与 25。
- **构建：** 完整检出（含本地 AAR 与预编译 ARM64 库）并配置 Android SDK 后，运行 `./gradlew architectureCheck :app:assembleDebug`。Windows 用 `gradlew.bat`。Debug APK 在 `app/build/outputs/apk/debug/`，不替代正式签名。
- [模块架构](https://github.com/xiaozhe7772222/tianxuan/blob/v0.46.0/docs/ARCHITECTURE.md) · [构建与测试](https://github.com/xiaozhe7772222/tianxuan/blob/v0.46.0/docs/COMMANDS.md) · [0.42 跨项目工程对照](https://github.com/xiaozhe7772222/tianxuan/blob/v0.46.0/docs/engineering/v0.42-comparison.md) · [正式发布说明规范](https://github.com/xiaozhe7772222/tianxuan/blob/v0.46.0/docs/releases/POLICY.md)

## 作者与贡献者

- **天玄 GitHub 仓库维护者：** [@xiaozhe7772222](https://github.com/xiaozhe7772222)。历次代码贡献见 [GitHub 贡献者](https://github.com/xiaozhe7772222/tianxuan/graphs/contributors)及提交历史。
- **GitHub 历史贡献：** [@MonkeyCode-AI](https://github.com/MonkeyCode-AI) 也有已归属的历史提交；其他贡献以仓库记录为准。
- **版本开发协作：** Codex；所用模型、实际分工和验证范围按版本说明披露，不替代作者与版权署名。
- **许可与来源：** [GPLv3 许可证及原有版权声明](LICENSE) · [第三方许可](https://github.com/xiaozhe7772222/tianxuan/blob/v0.46.0/docs/THIRD_PARTY_LICENSES.md)。

先看[贡献指南](https://github.com/xiaozhe7772222/tianxuan/blob/main/CONTRIBUTING.md)。欢迎在 Issue 里附上天玄版本、设备型号、Android 版本、所用发行版和复现步骤；请先删去日志中的凭据、私人文件路径和会话内容。
