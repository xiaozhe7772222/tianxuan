# 天玄 · TianXuan 0.39.0 开发预览

这轮不是换一套太墟皮肤。天玄的北斗七门直接对应应用能力；看见星名，也能看见用途和下一步动作。

- 首页星图和天枢聊天使用同一幅北斗标记，保留旧界面的主题选择与深浅配色。
- 玉衡从已有项目打开 Git；没有项目时指向智坊。AI 提交说明只发送实际暂存的改动，不读取未暂存差异给模型，生成结果只是草稿。
- 中英文界面都保留清楚的功能名。内置提示与明确选用的模板以天玄自己的称呼和语气为主，不覆盖用户保存的自定义提示。
- 系统仍使用原有包名和数据库。北斗标记是产品示意，不是实测星图，也不做占测或预言。

---

# 天玄 · TianXuan 0.38.0 开发预览

以天玄 0.37.0 为底，融合 [太墟 v1.18.0（50bccfee）](https://github.com/taixu-lab/taixu/releases/tag/v1.18.0) 中经过适配的改动。保留天玄的提示词、星象体验、知识库、包名和现有数据库迁移链。

- **聊天**：草稿、附件及固定工具按会话隔离，发送绑定到操作发起时的会话。
- **任务与审批**：下一轮队列不会被上一轮清理；审批恢复核对运行归属和准确的工具请求，不重放过期或未知结果。
- **项目与终端**：ZIP 保留空目录、空项目和唯一的项目子目录，提供进度、取消和失败清理；终端按项目与 Linux 发行版复用，项目无法解析时不默默跳到其他目录。工坊同时绑定本次构建产物与 Debug/Release 变体，不再选中时间戳较新的旧 APK。
- **诊断与构建**：避免在截断日志和 HTTP 诊断时拆开 Unicode 字符；升级至 Kotlin 2.4.21、Gradle 9.8.1 和 OkHttp 5.5.1。预览发行核对源码、APK 与摘要，不覆盖已有发行文件。

本次调整日期：2026-12-13。Unicode 剪裁及相关回归以太墟作者王克斌在 [a3af10dc](https://github.com/taixu-lab/taixu/commit/a3af10dc9a11cbf90786350e6b3b93b3faddc886) 的 GPLv3 实现为基础，其余移植设计按天玄架构适配。详见 [派生与兼容说明](https://github.com/xiaozhe7772222/tianxuan/blob/integration/taixu-v1.18.0/docs/TAIXU_LINEAGE.md)。

ARM64 / Android 10 及以上。预览用独立包名，不覆盖正式版；如果早期 TianXuanDev 的签名不同，也不能原地覆盖，切勿先卸载未备份的数据。当前既有终端原生库仍未保证在 16 KiB 内存页设备上运行。以下保留历史发布记录。

---

# 天玄 · TianXuan v0.37.0

这一轮保留天玄原生界面和运行环境，重点改进工作区交付、聊天阅读与审批恢复。

- **构建与安装**：区分构建成功、已提交系统安装器和实际安装完成，避免把安装失败报成成功。
- **聊天阅读**：离开最新消息阅读历史时，分段回复不应把用户拉回底部；可主动回到最新。
- **审批恢复**：正在等待确认时，迟到的工具结果不能清掉该状态；恢复时按当前操作匹配审批。
- **下载更新**：用受限的暂存下载，校验安装包后才允许交给系统安装器。

TianXuanDev 预览使用单独包名，不覆盖正式版，不继承正式版数据。 若设备已有由不同证书签名的 TianXuanDev，Android 也会拒绝覆盖；不要为试装删除未备份的数据。正式版发行必须沿用官方签名或已有受信任的签名轮换，不能用本地预览包替代。

---

# 天玄 · TianXuan v0.36.0 发布记录

> **发布时间**：2026-10-15  
> **版本号**：v0.36.0（`appVersionName = 0.36.0`，`appVersionCode = 48`）  
> **支持范围**：Android 10+ · arm64-v8a（无 Root / PRoot 沙箱）  
> **性质**：全部 DSH 增强真实接入运行链路 — 从死代码到生效

---

## 🎉 版本亮点

v0.36.0 是本项目的关键转折点：此前 v0.30–v0.35 定义的 19 项 DSH 对齐增强中，大部分只是"类型已定义、编译已通过"，但从未被实例化或调用（死代码）。本版本将全部增强真实接入运行链路，每一项都在实际执行路径中生效。

### 接线总览（全部真实生效）

| 增强项 | 接入点 |
|--------|--------|
| RepeatToolReminder | ToolExecutor.execute() 前置检查，防模型死循环 |
| ToolTimeoutPolicy | ToolExecutor.execute() withTimeout 强制，豁免 BASE/PROCESS/ASK_USER |
| SpillPolicy | ToolExecutor 返回前 token 预算截断 |
| DelegationDepthGuard | SubagentOrchestrator.executeSubagents() 递归深度强制（MAX_DELEGATION_DEPTH=5） |
| SessionRepair | RecoveryManager.recoverSession() 崩溃恢复标记 |
| ApprovalAuditWriter | ApprovalPolicyEngine.createRequest() 审批审计事件 |
| PtcDispatchLogger | ToolExecutor.executeBatch() 子调度日志 |
| SkillRegistry | ToolExecutor.LOAD_SKILL 提供者注册表查找 |
| SkillFilesystemProvider | SkillRegistry.registerProvider() 文件系统技能发现 |
| SessionProjectionRegistry | HarnessLoop.executeSessionRun() Completed 驱动 |
| SessionStatsProjection | SessionProjectionRegistry 注册 |
| SessionTurnOutlineProjection | SessionProjectionRegistry 注册 |
| PlanModeProjection | SessionProjectionRegistry 注册 |
| PtyReadinessTracker | NativePtySession 数据读取路径 + readinessState()/resetReadiness() API |
| TerminalSanitizer | NativePtySession 数据读取路径 |
| TurnEndReason | TurnRunner.toTurnEndReason() 扩展 |
| SurfaceOp | CompactionManager.compact() payload |
| ToolPairingBalance | CompactionManager.compact() 切口平衡 |
| JobRegistry | Koin 单例注册 |

### Koin 装配
全部新增组件注册为单例：RepeatToolReminder / SpillPolicy / JobRegistry /
SessionProjectionRegistry / SkillRegistry / ApprovalAuditWriter / PtcDispatchLogger。

### 关键修复
- RecoveryManager 构造器新增 messageStore: SessionTreeStore（SessionRepair 依赖）
- ToolTimeoutPolicy.shouldEnforce() 豁免自带超时工具，避免双重超时冲突
- execute() 审批逻辑保留原样，awaitingApproval / approvalDeferred 字段不丢失

---

## ⬆️ 升级说明

- 覆盖安装即可，无需清空数据；
- 从 v0.34.0 起 DB schema 已升级到 57（会话谱系字段），自动迁移。

---

# 天玄 · TianXuan v0.35.0 发布记录

> **发布时间**：2026-10-15  
> **版本号**：v0.35.0（`appVersionName = 0.35.0`，`appVersionCode = 47`）  
> **支持范围**：Android 10+ · arm64-v8a（无 Root / PRoot 沙箱）  
> **性质**：DeepSeek Harness 全核心机制对齐 — 33 项增强

---

## 🎉 版本亮点

v0.35.0 完成了 DeepSeek Harness (DSH) 全核心架构机制的对齐增强，从 v0.22.0 到 v0.35.0 共发布 14 个版本，累计 33 项 DSH 对齐增强，涵盖会话事件日志、压缩安全、投影系统、PTY readiness、技能注册表、PTC 运行时、守卫策略、作业注册表、审批审计等全部核心机制。

### DSH 对齐增强总览（33 项）

#### 会话事件日志与谱系（v0.31–v0.32）
- TurnEndReason 七态归因（Completed/Aborted/Blocked/Error/MaxTokens/Interrupted/Forked）
- SurfaceOp append/replace（压缩在 surface 上的原子操作）
- Session lineage trace（DB schema 57：parentSessionId/isSeeded/origin/delegationDepth）
- Session Repair（崩溃恢复合成 TurnEndReason.Interrupted）

#### 压缩安全（v0.34）
- ToolPairingBalance：压缩切口平衡检测，防止切口落在 tool_call/result 之间
- CompactionManager surfaceOp + turnEndReason 接线
- 摘要收敛校验：LLM 摘要不得比被折叠段更长

#### 会话投影系统（v0.34）
- SessionProjectionRegistry：状态驱动纯折叠注册表
- SessionStatsProjection：全日志统计（轮次/步数/工具调用/token 估算）
- SessionTurnOutlineProjection：轮次大纲折叠（prompt/response 预览）
- PlanModeProjection：计划模式状态投影

#### PTY readiness 协议（v0.33）
- TerminalSanitizer：流式 CSI/OSC 转义净化器
- BoundedTextBuffer：有界输出缓冲（字节+行数双上限）
- PtyReadinessTracker：三级证据链就绪判定
- PromptMarker：OSC 133;D 标记 + bash 环境变量模板

#### 技能系统（v0.30, v0.33, v0.34）
- 技能 catalog 摘要缓存
- SkillProvider 接口 + SkillRegistry 分层注册表
- SkillFilesystemProvider：AgentSkillRepository 包装为 SkillProvider
- renderSkillContent：<skill_content> 模型可见标准化格式

#### PTC 运行时（v0.33, v0.34）
- PtcRuntime 接口 + PtcRunResult/PtcRunFailure 类型系统
- PtcDispatcher：并发子调用调度（PARALLEL/EXCLUSIVE + 有序提交）
- JsonPtcRuntime：JSON 工具调用序列程序格式实现
- PtcDispatchLogger：子调度日志写入会话事件流

#### 守卫策略（v0.35）
- RepeatToolReminder：连续相同工具+参数调用检测，阈值 [3,5,8] 注入提醒
- ToolTimeoutPolicy：每工具超时强制表（31 个工具全覆盖），TOOL_TIMEOUT 错误码

#### 作业与审批（v0.35）
- JobRegistry：后台作业生命周期管理（注册/结算/终止/查询）
- ApprovalAuditEvent：approval/asked + approval/decided 结构化审计事件

#### 其他增强（v0.22–v0.29）
- Retention sealed 类型、文件版本守卫、warn-then-block 重复检测
- 子代理任务持久化冷恢复、CommandResult timedOut/aborted 互斥
- Cron/Weekly 调度、MCP 子进程环境清洗、输出双段保留
- 文件效果三级沙箱、batch 工具、MCP 图片 content block 处理
- chroot（ROOT 模式）、品牌清理、LeakCanary 修复

---

## ⬆️ 升级说明

- 覆盖安装即可，无需清空数据；
- DB schema 从 56 升级到 57（新增会话谱系字段），自动迁移。

---

# 天玄 · TianXuan v0.19.1 发布记录

> **发布时间**：2026-09-28  
> **版本号**：v0.19.1（`appVersionName = 0.19.1`，`appVersionCode = 28`）  
> **支持范围**：Android 10+ · arm64-v8a（无 Root / PRoot 沙箱）  
> **性质**：Hotfix · 紧急修复 v0.19.0 升级后终端/会话启动闪退

---

## 🐛 问题修复

### 存储挂载越界路径导致会话启动必闪退

- **现象**：部分用户升级 v0.19.0 后，启动终端 / 智枢 / 构建任务即闪退，崩溃日志为 `IllegalArgumentException: 容器挂载仅允许位于 /mnt 或 /sdcard 内`；
- **触发条件**：曾在「设置 → 存储挂载与共享」添加过**容器路径不在 `/mnt` 或 `/sdcard` 内**的自定义挂载点（历史版本保存时校验不完整，脏数据已入库），此后每次会话启动都会复现，重装应用也无法恢复；
- **修复内容**：
  - **运行时自动过滤**：会话启动时自动忽略非法挂载绑定并记录告警日志，不再导致崩溃——存量脏数据用户升级后即可正常使用；
  - **保存前置校验**：新增挂载点时立即校验容器路径（必须位于 `/mnt` 或 `/sdcard` 内）与宿主路径（必须位于共享存储内），越界路径直接拒绝入库，杜绝再次产生脏数据；
  - **无效绑定可视化**：设置页列表中的存量非法绑定会标红提示「无效挂载」及具体原因，引导删除重建；
  - **校验规则收敛**：挂载路径安全规则统一收敛至 `StorageMountBinding` 模型层，由 PRoot 命令构建、运行时过滤、设置页校验三处共用，防止规则漂移；PRoot 侧防挂载逃逸的最终防线保持不变。

---

## ⬆️ 升级说明

- 覆盖安装即可，**无需清空数据**、无需重装；
- 存在无效挂载点的用户升级后，可在「存储挂载与共享」页看到标红的无效条目，删除后重新添加合规路径即可恢复映射。

---

## 💡 临时解法（停留在 v0.19.0 的用户）

在升级前，可通过以下方式临时恢复使用：进入 **设置 → 存储挂载与共享 → 自定义映射绑定**，删除不需要或路径可疑的条目（尤其是容器路径不是 `/mnt/...` 或 `/sdcard/...` 开头的），删除后新建终端即可正常启动。

---

# 天玄 · TianXuan v0.17.0 发布记录

> **发布时间**：2026-09-21  
> **版本号**：v0.17.0（`appVersionName = 0.17.0`）  
> **支持范围**：Android 10+ · arm64-v8a（无 Root / PRoot 沙箱）

---

## 🎉 版本亮点

v0.17.0 集成了端侧离线翻译、Material You 壁纸色彩动态感知、深度吸收 RikkaHub 与 Pi 智能体架构精华，并全面下沉 Markdown 渲染引擎至通用组件层：

- **Google ML Kit 端侧离线翻译**——无网络依赖、无需配置 API Key，模型离线下载进度可见，端侧高速翻译；
- **Material You 壁纸动态取色与实时刷新**——支持遵循系统壁纸的动态配色系统，与澄明 (Liquid Glass) 双主题随心切换；
- **Agent Harness 架构进化**——吸收容错编辑、Prompt Caching、视觉直通、Split-Turn 与机械摘要文件足迹，修复高并发下 OOM 隐患；
- **全应用 Markdown 富文本预览**——版本更新弹窗与“关于”更新日志全面支持富文本排版预览，体验升级。

---

# 天玄 · TianXuan v0.10.0 发布记录

> **发布时间**：2026-09-03
> **版本号**：v0.10.0（`appVersionName = 0.10.0`，`appVersionCode = 16`）
> **支持范围**：Android 10+ · arm64-v8a（无 Root / PRoot 沙箱）

---

## 🎉 版本亮点

v0.10.0 是本轮迭代中最具「可观测、可恢复」意义的一个版本：

- **浏览器获得 Hook 引擎与 CDP 级调试能力**——可注入式拦截、断点、Worker 级 Fetch 拦截，并配套网络时间线面板，浏览器行为第一次可以被精确观察与调试；
- **对话正式支持「回退」**——基于 SessionFork 会话树派生的 Rewind/Checkpoint 机制，配每轮文件快照与磁盘持久化，重大操作前随时可撤回；
- **Agent 记忆升级为语义模型**——冲突去重、revision、pinned、新鲜度语义，配合 Room 数据库迁移（43→44）；
- **Skill 导入体验全面增强**——目录递归发现、任意位置导入、ZIP 批量导入、自动去重。

---

## ✨ 新功能

### 浏览器：注入式 Hook 引擎与 CDP 调试

- **注入式 Hook 引擎**：内置浏览器支持脚本注入式 Hook，可对页面行为进行拦截与改造；
- **CDP 断点 / Worker 级拦截**：通过 CDP 协议提供断点能力，并支持 Worker 级 Fetch 拦截，可观察页面网络请求全过程；
- **网络时间线面板**：在浏览器面板中实时查看网络请求时间线；
- **CDP 暂停横幅**：调试暂停时显示明确横幅提示，避免误以为页面卡死；
- **浏览器 MCP 动态端口**：Harness 侧浏览器 MCP 服务改为动态端口分配，避免端口冲突，并收敛 provider schema。

### Agent Harness：对话回退与 Checkpoint 快照

- **对话回退实装（Rewind）**：基于 **SessionFork 会话树派生**实现对话回退，可在不丢失上下文的前提下回到历史轮次；
- **「撤回到此轮」UI 入口**：聊天界面新增回退入口，一键撤回至指定轮次；
- **Checkpoints 每轮文件快照安全网**：每轮对话前对工作区文件做快照，为回退提供文件级安全网；
- **Checkpoint 快照磁盘持久化**：快照落盘，重启应用后仍可回退。

### Agent Harness：记忆语义模型（数据库 43→44）

- **记忆冲突去重 / revision / pinned / 新鲜度语义模型**：记忆条目支持冲突消解、版本（revision）、置顶（pinned）与新鲜度（recency）语义，Agent 的记忆更加可控、可维护；
- 对应 Room 数据库从 v43 迁移至 v44（详见下文「数据库迁移」）。

### Agent Harness：子智能体调度与预算控制

- **write_paths 写租约波式调度**：子智能体的文件写路径以「写租约」方式波式调度，避免多智能体并发写冲突；
- **父级 facts pack**：子智能体向父级回传结构化 facts 打包，汇总信息更规整；
- **汇总注入预算控制与超限分页落盘**：子智能体汇总注入增加预算控制，超限内容自动分页落盘，避免长文本丢失或撑爆上下文。

### Skill 导入与管理

- **Skill 目录递归发现**：设置页自动发现嵌套目录中的 Skill；
- **任意位置自选目录导入**：支持从任意目录手动选择导入 Skill；
- **Skill ZIP 批量导入**：支持 ZIP 包形式批量导入；
- **目录自动发现批量导入**：自动扫描 `attachments/skills` 与工作区 `skills` 目录，按 resourcePath 去重批量导入。

### 工作区（Workspace）

- **GitHub 导入实时进度**：GitHub 导入弹窗实时展示 `git clone` 进度与百分比，长任务不再「干等」。

---

## 🐛 问题修复

- **终端**：修复进入终端时 `scrollToItem(-1)` 导致的闪退；
- **Harness**：修复异常历史导致 DeepSeek 返回 400 `tool_calls` 序列错误；
- **Harness**：修复 DeepSeek 思考模式下工具调用轮未回传 `reasoning_content` 的问题；
- **Harness**：修复子智能体超时后工具调用计数归零的问题；
- **聊天**：图片下载增加反爬规避，并修复本地图片渲染问题；
- **浏览器**：tab id 前缀归一，修复 URL 含反引号导致的解析清洗异常；
- **设置**：候选模型过多时限制高度内部滚动，避免撑爆弹窗底部黑屏；
- **运行环境**：在线 Android 套件补齐 JDK 规范路径软链接，修复智坊签名环境误报缺失；
- **构建预检**：CMake/Ninja 按 `has_native` 门控，并按实际缺失项报错，避免误报；
- **CI**：Release 流水线签名配置改写入 `keystore.properties`，放开 CI 签名限制。

---

## ♻️ 体验优化与重构

- **图标体系**：全量替换系统图标为 **Lucide 单色 SVG**，移除 `material-icons-extended` 依赖，应用体积与视觉统一性双收益；
- **代码清理**：移除死代码与未用依赖，Harness 侧去 BOM 与 `Duration.milliseconds` 迁移清理。

---

## 📝 文档

- 导航文档同步 Hook 引擎与 CDP 调试能力（见 `docs/AI_NAVIGATION.md`、`docs/BROWSER_DESIGN.md`）。

---

## ⚠️ 数据库迁移说明

本版本将 Room 数据库从 **v43 迁移至 v44**，迁移内容为记忆语义模型相关字段（含 `expiresAt` 默认值修正为 `DEFAULT NULL` / 小写 `null`）。

- 升级安装后数据库将自动迁移，**无需手动操作**；
- 迁移不可降级回退，如因故需要回退到旧版本，请先备份工作区与对话数据。

---

## 🔖 提交范围

自上一发布（v0.9.0）以来共 **30 个提交**（含发布提交），覆盖 `harness` / `browser` / `chat` / `settings` / `workspace` / `terminal` / `runtime` / `database` / `ci` / `components` 等模块。

---

*掌中天玄，七星为枢。愿每一次意图，都能落成可检查的结果。*
