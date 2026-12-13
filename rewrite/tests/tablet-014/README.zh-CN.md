# 0.1.4 平板预览：示例计数与实际回读分开留证

**本目录只有静态或合成样本，没有新增真机结果。** 验证器只读标准输入。它不运行 Git、Flutter、签名或 Android 工具，不连接平板，不访问网络，不发输入，也不重新检查私有证据原件。

0.1.4（5）锁定 `11eac7c44c15273806a609ec3ec5b0b831b3bcef`、独立包 `top.wkbin.tianxuan.rewrite`、预览签名和整包 SHA-256。对照[组包前输入门](../preview-inputs/README.zh-CN.md)与[本版构建回执](../../build-evidence/ide-preview-11eac7c/README.zh-CN.md)。仍沿用[0.1.3](../tablet-013/README.zh-CN.md) 经核对未改的控件语义和停手条件，**不继承旧版安装、前台、保存、授权或交互结论**。两个版本的回执不可互用。

## 运行与判读

从仓库根目录运行。Node.js 24（实测 24.24.0），不用安装第三方依赖。

```sh
node --test rewrite/tests/tablet-013/verify.test.mjs rewrite/tests/tablet-014/verify.test.mjs
node rewrite/tests/tablet-014/verify.mjs < rewrite/tests/tablet-014/fixtures/complete.ndjson
# 完整合成样本也应退出 2。已有授权的本地私有回执才用下行：
node rewrite/tests/tablet-014/verify.mjs < "$PRIVATE_TRACE"
```

| 退出码 | 含义 |
|---|---|
| 0 | `physical-record-consistent`：标作真机的完整记录在字段层面自洽。不能证明记录真实、设备当前状态、权限或生产可用性。 |
| 1 | `invalid`：来源、时间、形状、动作、顺序、前后观察或计数矛盾。只给固定错误码，不回显输入。 |
| 2 | `static-only`、`synthetic-only`、`partial`、`blocked`。合成完整、模拟失败都归 2。 |
| 3 | `failure-recorded`：真机格式明确记录未成功的步骤。不自动重试，不将失败行计为成功。 |

先看 `origin/status`，再看 `state/reason/firstUnconfirmed`。输出中的 `coverageInRecord` 只描述记录内已确认的过去，`lastObservedFooter` 是最后一次**实际看见**的底栏及其步骤，不意味着当前值。缺失时为 null。`inputEventsInRecord` 是记录的动作尝试数，不是底层触点数。`permissionsVerified`、`externalWorkspaceVerified`、`independentlyVerifiedDevice`、`fullParity` 永远为 false。

## 记录中的 18 步

精确输入和观察字段见 [contract.mjs](contract.mjs)，逐行范例见 [complete.ndjson](fixtures/complete.ndjson)。下表的 **开/存** 是屏幕原文「本次临时示例 · 打开 N 次 · 保存修改 M 次」。只记当前临时示例中已完成的外层打开、实际提交不同正文的保存。列目录、复用已开标签、未修改保存、保存时的内部读取、仅开始请求都不累加。不是能力位，也不是已完成文件列表。

| 序号 | 行 | 开/存 | 必须额外核对 |
|---|---|---|---|
| 1 | installed | null | 独立读取已安装包的包名、版本名、版本号、整包及证书 SHA-256。不能用候选清单代填。 |
| 2 | foreground | 0/0 | 本次观察确认为目标前台、OPD2413、API 36、arm64-v8a、4096 字节页，示例工作区无标签，原生任务策略提示匹配。 |
| 3 | entries | 0/0 | 只看到运行环境和快速打开入口，尚无交互。 |
| 4 | runtime | null | 「运行环境 · 只读」「尚未收到宿主检测结果」及只读说明均可见，没列出检测项、刷新或授权提示。 |
| 5 | dismiss | 0/0 | 关闭面板，仍是同一项目，快速打开入口可见。 |
| 6 | finder | null | 打开对话框，空查询，当前目录依次有 src 和 README.md。 |
| 7 | filter | null | 输入 README，唯一结果为 README.md 文件且已选中。 |
| 8 | pick | 1/0 | 选择结果进入干净的单个标签，完整原文匹配。 |
| 9 | reuse | 1/0 | 再选根目录同一文件，仍是一个干净标签，保存按钮禁用；不点击禁用控件。 |
| 10 | focus | 1/0 | 文本框已聚焦，选区为原文末尾 48:48（UTF-16）。 |
| 11 | append | 1/0 | 在原有最后一个 LF 后追加一次 `TX014CHECK`，不另加换行。整段文本匹配，未保存。 |
| 12 | compare | 1/0 | 本地草稿对比而非 Git；+1/−0，第 4 行新增标记，文件末尾无换行。 |
| 13 | editor | 1/0 | 回到编辑，草稿及可保存状态没有变化。 |
| 14 | save | 1/1 | 保存完成，无错误，草稿干净，按钮禁用。**到这里仍未回读。** |
| 15 | close | 1/1 | 关闭标签，无保存弹框、无文本框、没有标签，根目录文件行可见。 |
| 16 | reopen | 2/1 | 从文件树重开，单个干净标签，编辑框全文 SHA-256 匹配且标记恰好一次。 |
| 17 | runtimeAgain | null | 再打开运行环境面板，仍无宿主检测结果；2/1 不能推导出项目读写权限。 |
| 18 | dismissAgain | 2/1 | 关闭面板，底栏仍为 2/1，全文和标签状态仍匹配。 |

固定 15 个动作、13 个可见底栏检查。模态窗口遮挡时 footer 必须为 null，不从上次观察补写。其余必要控件或底栏不可见、目标不唯一时，这条固定路径不能继续；不能跳步、猜坐标、伪造观察或把另一窗口的内容拼入记录。文本摘要按完整 UTF-8 原文计算，不 trim、不替换换行。只读回标记、只看到计数增加、只看到保存按钮禁用都不能证明回读。若保存了旧快照后用户又有新草稿，计数可增加但不表示当前草稿已保存；本流程不能据此继续关签。

## 字段、停手和失败

- 输入是紧凑 NDJSON，严格 UTF-8、无 BOM，每一行须逐字节等于 `JSON.stringify(JSON.parse(line))` 并以 LF 结尾。最多 64 KiB、1 行首部和 18 行事件。拒绝重复键、额外字段、CR、空行、跳步和乱序。任何已观察前缀都可停留在 partial。
- 首行固定 `schema/origin/run/candidate/scope/privilegedInput`。候选另钉住源码清单和输入门原始字节的摘要；这些哈希只标识构建，不能作为设备证据。scope 仅为 isolated-example，privilegedInput 必须为 false。静态来源 static-apk 的 run 为 null 且没有事件；synthetic 使用 fixture-014、专用别名和固定日期；physical-tablet 只接受同一次的实际观察。
- 每行固定 `seq/run/timeUtc/source/proof/step/gate/operation/state/postGate/observation/footer`。真机记录使用 32 个小写十六进制字符的随机运行别名、严格递增的毫秒 UTC 时间（以 Z 结尾）。来源：安装身份核对为 package-check，前台检查或停手为 device-state，其余 UI 观察为 manual 或 ui-automator。proof 为该步独立私有证据的 SHA-256，不得借用包、证书、输入门、源码、正文摘要或其他行的证据。检查器不读取这些原件，无法排除造假或漏记。私有回执不提交，不传真实 PID、设备序列号、用户内容、截图、日志、令牌或私人路径。
- gate 表示当前观察或操作前重新核实的屏幕、锁屏、前台包、界面层级、唯一目标和连续性。成功动作另有 postGate，要求观察结果时仍是同一进程、同一示例且目标唯一。instance 和 example 是两个**不同**的 16 位小写十六进制别名，分别关联本次观察到的进程和不中断的示例会话，不是应用内部对象 ID。不能从项目名称、进程相同或计数相似推算示例连续；无法确认就停。示例更换后应使用新记录，从 0/0 实际确认，不继承原状态。
- 操作前遇到息屏、锁屏、他应用前台、层级不符、目标缺失或多重、进程或示例变化，使用 state=stop。按 STOP_GATES 留已知条件，不知道的值为 null，其他应用只记 other，不读其具体内容。示例不明用 example=null。operation、postGate、observation、footer 必须全为 null。不能唤醒、解锁、拉回前台、操作其他应用或继续追加。
- 已尝试但结果丢失时不能改写为未点击。state=failed，保留尝试动作，postGate 和 footer 为 null，observation 只含 reason：unexpected-result、unreadable、target-lost、unexpected-prompt、crash 或 example-changed。两种**可见且明确**的失败另验同目标 postGate、错误原文和未增长的底栏：首开或重开读拒绝 read-rejected；保存冲突 save-conflict，原草稿仍脏且可保存。失败必须终止，不在用户项目制造故障。

固定样本还有 [旧版本](fixtures/previous-version.ndjson)、[静态](fixtures/static-only.ndjson)、[只见入口](fixtures/entries-only.ndjson)、[息屏](fixtures/screen-off.ndjson)、[锁屏](fixtures/locked.ndjson)、[其他应用](fixtures/other-app.ndjson)、[保存前失焦](fixtures/lost-before-save.ndjson)、[同进程换示例](fixtures/replaced-example.ndjson)、[读拒绝](fixtures/read-rejected.ndjson)、[保存冲突](fixtures/save-conflict.ndjson)。真机格式只在单元测试内用临时形状校验，未导出任何所谓真机样本。本流程不验跨进程持久化、外部工程、Root、chroot、生产终端、物理键盘或全量平板适配。
