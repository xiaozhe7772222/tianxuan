# 0.1.3 平板 IDE：从前台到同进程回读的离线回执

**这里没有新增真机结果。** 这是针对独立预览包的一条窄流程，不是自动化驱动。程序只解析标准输入，不连接设备、不安装或启动应用、不访问网络、不读取截图、日志或 APK，不生成或发送输入事件。

- [构建记录](../../build-evidence/ide-preview-5edcdc0/apk-checks.json)和[四版回执链](../preview-chain/README.zh-CN.md)解决源码、归档和构建证据的一致性。此处只以公开的包身份为锚，不重复验签、ELF 或压缩包检查。基线 `ops/README.md` 的发布说明与运行时分支 `ops/VERIFY_NATIVE_APK.md` 的静态检查不能充当平板回执。
- [22 步通用模板](../tablet-trace/README.tablet.zh-CN.md)仍单独保留。0.1.3 的额外流程只覆盖只读面板、快速打开、草稿对比和一次关闭后回读，不合并计数。预览源码中的 `tablet_app/TABLET_SMOKE_RECEIPT.zh-CN.md`（0.1.0）和 `tablet_app/TABLET_0.1.1_AND_CHROOT.zh-CN.md` 只说明各自版本，不能继承已保存、已安装或前台状态。
- 锁定 `5edcdc0e342a4a1d804b4ac64fcf599199ae45df`，`top.wkbin.tianxuan.rewrite`，`0.1.3`（4）。[字段定义](contract.mjs)固定最终 APK 和预览签名证书的 SHA-256。不接受其他同名、同大小、重新编译或仅语义版本相同的包。

## 运行

仓库根目录，Node.js 24（实测 24.24.0），无需安装依赖：

```sh
node --test rewrite/tests/tablet-013/verify.test.mjs
node rewrite/tests/tablet-013/verify.mjs < rewrite/tests/tablet-013/fixtures/complete.ndjson
# 上行预期退出 2，而非通过。仅在已有私有回执时使用：
node rewrite/tests/tablet-013/verify.mjs < "$PRIVATE_TRACE"
```

只解析 stdin。输出一条 JSON，退出码含义如下：

| 码 | 解释 |
|---|---|
| 0 | `physical-record-consistent`：标成真机的 15 项记录内部一致，**不是设备取证成功**。 |
| 1 | `invalid`：格式、来源、次序、关卡、动作或预期结果矛盾。报错只含固定原因码，不回显输入。 |
| 2 | `static-only`、`synthetic-only`、`partial` 或 `blocked`。即便合成样本走完全程或模拟失败，仍是 2。 |
| 3 | `failure-recorded`：真机格式的记录明确报告失败。失败步骤不计为完成。 |

`state` 描述记录内进度，不能脱离 `origin` 和 `status` 解读。`coverageInRecord` 仅统计同一次记录中已经确认的步骤；`targetForegroundObserved` 是此前观测，不代表此刻仍在前台。`firstUnconfirmed` 指首个未确认步骤；`inputEventsInRecord` 是本契约中的已尝试动作个数，不是 Android 底层触摸事件数。检查器不会独立核验私有证据的内容与来源，不能排除伪造或漏记，`independentlyVerifiedDevice` 和 `fullParity` 始终为 false。

## 谁可以写什么

固定样本只用于离线测试。见 [完整合成序列](fixtures/complete.ndjson)、[仅看到入口](fixtures/entries-only.ndjson)、[静态身份](fixtures/static-only.ndjson)、[旧版](fixtures/previous-version.ndjson)、[息屏](fixtures/screen-off.ndjson)、[锁屏](fixtures/locked.ndjson)、[其他应用前台](fixtures/other-app.ndjson)。旧版样本模拟匹配失败，不是在陈述当前安装版本。测试中另有仅内存构造的字段形状，不导出为真机回执。

1. 输入为无 BOM 的严格 UTF-8 NDJSON，最多 64 KiB。每行等同 `JSON.stringify(JSON.parse(line))`，LF 结尾，不得有空行、CR、重复键、额外字段。首行是 `schema/origin/run/candidate/scope/privilegedInput`，其后最多 15 行，不得跳步；可在任何已记录前缀结束。只接受 `isolated-example` 和 `privilegedInput:false`。
2. 静态 `static-apk` 的 `run` 为 null 且不得有事件。合成 `synthetic` 用 `fixture-013`、`fixture` 来源、`fixture-N` 证据、2000-01-01 零时第 N 秒和专用进程别名。真机 `physical-tablet` 仅可填本次实际观察，不照抄样例或声明过去版本的观察。每次独立分配 32 位小写十六进制运行别名；同一应用进程用同一个 16 位小写十六进制别名。不能拿设备序列号、真实 PID 或私有路径作别名。
3. 事件固定 `seq/run/timeUtc/source/proof/step/gate/operation/state/postGate/observation`。序号从 1 连续递增；时间为 UTC、毫秒精度、以 Z 结尾且严格递增，不用夹具日。真机核对安装身份用 `package-check`，前台检查或停手用 `device-state`，其他界面步骤用 `manual` 或 `ui-automator`。每步 `proof` 是覆盖该步检查与结果的独立私有证据 SHA-256，不得重复或借用包、签名、文本摘要。摘要与别名不得全为同一字符。私有证据由获授权人员另行核实；不提交实际回执、用户内容、截图或原始日志。
4. `gate` 为本步操作前的即时观察；每个成功动作必须另有 `postGate`，表示已重新观察到结果。二者都需要屏幕可交互、未锁定、前台包和界面层级属目标、目标唯一、进程一致。匹配数指该步的指定控件或观察区域，不是整页节点数。前三步没有输入，`postGate` 为 null；独立身份核对也不代替界面门槛，`gate` 为 null。输入必须对应实际可见且唯一的语义目标，不能盲点坐标。`README.md:editor` 和 `README.md:tree` 分别指该文件的文本框和根目录文件行，是记录别名，不是 Android resource-id。
5. **动作前不满足条件就停。** 在待核对步骤写 `state:stop` 和 [STOP_GATES](contract.mjs) 中对应的屏幕、锁屏、前台、层级、匹配数或进程状态，未知值保持 null；新进程也必须停。此时 `operation/postGate/observation` 全为 null，只记已知条件，其他应用仅标 `other`。不得唤醒、解锁、拉回前台、重试或对其他应用输入。不要清理旧数据使前置条件成立。
6. **已有动作但结果不符**不能倒写成未点击。保留实际尝试的固定动作，使用 `state:failed`、`postGate:null`、`observation:{"reason":"…"}`。原因限 `unexpected-result/target-lost/crash/unreadable/unexpected-prompt`。遇到授权弹框不点确认。阻塞、失败或身份不符之后都不允许拼接后续步骤；新尝试必须独立留证。

## 15 步的观察下限

下表是精确字段 [STEPS](contract.mjs) 的判读方法。成功观测为 `state:recorded`，不是对程序下发命令。

| 步骤 | 必须有的观察 |
|---|---|
| 1 installed | 单独读取已安装包的包名、版本名、版本号、整包和证书摘要。已知字段不符立即阻塞。无法核实填 null；包名未知或非目标时，其他四项一律 null，非目标只记 `other`。 |
| 2 foreground | 本次实际核对 OPD2413、API 36、arm64-v8a、4096 字节页及目标前台，示例工作区、无已开标签、原生策略加载提示均可见。不是用历史记录推算设备。 |
| 3 entries | 只确认运行环境与快速打开两个语义入口。此时零输入，面板和快速打开操作均未验。 |
| 4 runtime | 打开后同时核对「运行环境 · 只读」「尚未收到宿主检测结果」「此处不会申请授权、安装环境或修改设置。」和关闭控件。没有检测项、请求刷新或授权提示。空报告不会逐项显示「未检测」，也不证明 Root、chroot 或任何后端可用。 |
| 5 dismiss | 关闭面板，重新观察示例工作区和快速打开入口。 |
| 6 finder | 打开对话框，根目录查询为空，依次看到 src 文件夹与 README.md 文件。 |
| 7 filter | 输入 README；只剩 README.md 文件，且该行被选中。 |
| 8 pick | 选择该行；对话框消失，只有一个已加载的干净标签。检查完整原文 SHA-256，而非只看标题。 |
| 9 focus | 点入文本框，确认聚焦、末尾折叠选区 48:48（UTF-16），原文未变。 |
| 10 append | 在原末尾 LF 后追加一次 ASCII `TX013CHECK`，不另加换行。检查整段文本、唯一标记、未保存和保存可用。 |
| 11 compare | 「上次读取或保存 → 当前草稿（非 Git）」中为 +1/−0，第 4 行新增该标记且文件末尾无换行。 |
| 12 editor | 返回「编辑」后核对完整草稿仍在且未保存。 |
| 13 save | 点击保存后等候稳定状态，保存中/错误均为否、标签干净、按钮禁用。此时还不能算回读。 |
| 14 close | 关闭当前文件，无保存弹框、无标签、无文件文本框，根目录 README.md 文件行可见。 |
| 15 reopen | 从文件树重新打开该文件，单个干净标签，完整文本 SHA-256 与已编辑值一致、标记恰好一次。 |

文本摘要按编辑框原文的 UTF-8 字节计算，不做 trim 或换行归一化。只见标记、缺失完整文本、目标无法唯一定位或文件树不在根目录，不能补全成功记录。本流程不验证冷启动持久化、其他工作区、U+FEFF 或旧快照冲突的真机行为，也不覆盖旋转分屏、物理键盘、缩放、系统权限、运行时接入或完整生产迁移。
