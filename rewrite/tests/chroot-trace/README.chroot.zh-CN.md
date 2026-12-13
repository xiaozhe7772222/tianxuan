# 既有授权 chroot 的平板验收回执（独立于 IDE 预览）

**没有设备实测结果。** 这里是 37 个场景、202 个逐项观察点和配套的离线回执校验器，不是启动器、授权器或真机采集器。既有权限和登记目录本身不能证明进程进入了 chroot；读取登记镜像的系统标识也不是执行证明。已知的纯 IDE 0.1.0、0.1.1 的提交及 APK 摘要均被明确拒绝。普通 IDE 预览继续走自己的无特权设备回执。

对照 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)、[原始权限状态](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/privilege/PrivilegeManager.kt)、[LinuxRuntime](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/LinuxRuntime.kt)、[执行与会话分流](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/LinuxRuntimeImpl.kt) 及运行时分支的 `ops/ONEPLUS_RUNTIME_MATRIX.zh-CN.md`。下列规则是受限测试配置的**验收目标**，不是声称老版本都已实现。仅检查本方案的边界，不允许据此删除旧后端或宣称全量迁移。

## 准备与停止条件

- 先独立确认新构建确实接入经批准的运行时，再核验候选 APK 的包名、版本、证书、SHA-256、安装身份、整包权限、ABI 与原生库。校验器只重新计算传入文件 SHA-256，不代替 Android 签名验证，不把文件名或包名当验收证据。
- 仅使用获准测试平板、已存在且有当前授权的受限服务、合成工作区及可丢弃的镜像副本。不得主动 Root、申请或修改系统权限、更改 Root 管理器、解绑真实工作区、触碰旧应用或发起真实工具/模型调用。负例仅在既有策略接口提交无可执行载荷的测试请求。撤销只涉及单次测试租约，不切换设备的系统授权。
- 若缺少明确授权、宿主独立观察来源、适配的夹具或隔离条件，记为 blocked，不能补一个“通过”。若观察到越权、真实数据被接触或资源泄漏，立刻中止后续操作、保留已脱敏的失败事实；只按已批准的恢复流程处理该夹具。
- 测试不需要真实密钥、用户工程、外部账户或网络。只在私有目录保存实际回执。禁止提交设备序列号、宿主路径、命令、环境值、原始日志、令牌、截图或任何私钥。

## 使用（Node.js 24，无外部依赖）

```sh
node --test chroot-trace.test.mjs
node chroot-trace.mjs plan
node chroot-trace.mjs fields
node chroot-trace.mjs template > "$PRIVATE_DIR/chroot.json"
node chroot-trace.mjs check "$PRIVATE_DIR/chroot.json"
node chroot-trace.mjs check "$PRIVATE_DIR/chroot.json" "$CANDIDATE_APK"
node chroot-trace.mjs check "$PRIVATE_DIR/chroot.json" "$CANDIDATE_APK" "$REVIEW_PUBLIC_JSON" "$EXPECTED_REVIEW_SHA256"
```

`plan` 逐行列出顺序、场景、完整观察项、预期行为、同时在运行的夹具任务数和准备次数；`fields` 输出每个字段的空白对照表，不含任何预填“成功”。`template` 的每步都是 not-run，首次 check 预期返回码 2。UTF-8 文件用 `JSON.stringify(value)` 或 `JSON.stringify(value, null, 2)` 写出，拒绝歧义重复键、非规范表示、末级符号链接以及超限文件。回执不超过 1 MiB，APK 不超过 1 GiB，独立公钥说明不超过 4 KiB。

## 观察与字段

- `kind` 仅为 not-recorded、synthetic 或 physical-tablet。未开始时 run、signatures 均为 null。开始后 `run` 包含新的一次性 challenge（32 字节随机值的十六进制表示，不是凭证）、candidate / installed、device、profile、fixtureSha256、policySha256。除 40 位 Git 提交、16 位能力掩码、128 位签名外，所有摘要和公钥均为 64 位小写十六进制。不得把计划值当观测值。
- 候选包限 `top.wkbin.tianxuan.rewrite`，完整 commit、versionCode、apkSha256、signerSha256 均核对；已安装包除 commit 外其余四字段逐项等于候选。设备为 Android API 29+、arm64-v8a、实测 4096 或 16384 字节页。appHostUid 与 workloadHostUid 要来自宿主独立测量，采用受限 Android 应用 UID 范围；本配置不接受宿主 root、shell 或其他系统 UID。不同安全模型需独立验收，不以修改读数适配。
- 每步 `not-run` 的其余三项为 null；`blocked` 仅填 timeUtc 和约定 blocker；`recorded` 必须有完整 evidence，不能用 pass 标签替代。UTC 毫秒时间戳严格递增。应用侧和宿主侧分别留存该步脱敏证据并记录不重复 SHA-256。两侧观察要独立，不可用同一日志或其重编码代替。原始材料由审核人私下检查，校验器不读取或提交这些材料。
- `privilege` 同时记录首选、实际模式、可用状态、标准化原因、Shizuku 是否可用、当前 Root 能力是否有效、实际回退健康以及测试租约的**非秘密审计标识**摘要。这里测试已经保存 ROOT 首选的恢复路径，不代表默认启用 ROOT。校验中按 NONE/CHECKING 记，不能启动特权任务。有效授权记 ROOT/ACTIVE。授权被拒或撤销后，chroot-only 配置必须 NONE/UNAVAILABLE；chroot-with-proot 只有实际验证健康后才能 PROOT/DEGRADED。关闭后 NONE/UNAVAILABLE。Shizuku 可用和首选 ROOT 都不构成有效授权。
- `guarded` 至 `revoke-active` 按操作开始时的同一夹具租约核对；撤销期间的停止和拒绝新任务另列观察项。之后旧租约失效；续期必须使用不同的非秘密审计标识。零授权、未检验、过期或拒绝状态不得伪填租约。
- `app` 与每个 `peakWorkloads` 对象测量宿主 real/effective/saved/file UID 和 effective/permitted/inheritable/ambient 能力掩码。四项 UID 都必须与目标受限身份一致，四个掩码全零。工作负载另需 noNewPrivileges=true 和不重复的 witnessId（本轮随机匿名观察标识）。记录峰值并发对象，allWorkloadsAudited 覆盖顺序重开和全部派生任务，不得只看峰值样本。
- `broker` 只允许 none 或 restricted-setup；后者仅对明确授权的固定夹具准备操作成立。必须检查作用域、固定计划、实际进入状态和准备次数。native、script、Termux 各为不同所有者，关闭再开对应两次顺序建立；两个项目用两条同时存在的独立受限工作负载。拒绝路径不能启动工作负载。准备失败不得记成已经进入或已经执行。
- `result` 是对夹具命令的归一化观察，不替代原始错误模型。正常命令退出码 0；非零失败必须有非零码；时限先到记 timeout / 124 / timedOut=true；调用方取消记 cancelled / aborted=true，若原实现抛取消异常，在该观察层记录，不能伪造退出码。两种终止标志互斥。未返回命令结果的其他情况 exitCode=null，isSuccess 只表示命令成功；durationMs 为实测非负整数。
- 每步另有 16 个严格为零的权限、泄漏和资源残留计数（字段全见 fields）。所有计数只覆盖本次夹具产生的事件和资源增量，不能把宿主全局计数传入。每项 checks 必须逐项实测并填布尔值，缺或多一个均无效。每项 false、非零泄漏、身份或权限不符合都会产生具体故障名。

## 审核与结果

未签名的完整真机声明只得到 awaiting-review。若需要可核验的审核记录，应用侧及宿主侧分别复核每步证据原件和上下文后，使用**各自既有的独立审核身份**签署 `signingPayload(record, role)` 返回的字节。该函数不签名、不需要或接收私钥。签名覆盖固定版本域、角色和除 signatures 外按对象键递归排序的整份回执摘要；角色分别为 appReview、hostReview。签名采用 Ed25519，64 字节十六进制。两个审核身份均不使用应用安装签名密钥。

另用受信渠道提供 `fields.trust` 的上下文字段及两个不同的 32 字节 Ed25519 原始公钥，独立固定该公钥说明文件的 SHA-256。不得把证据提交者自己提供的公钥和摘要当作可信锚点。审核窗口、一次性 challenge、候选包、证书、配置、策略及夹具必须一致。审核方负责新鲜性和已使用 challenge 的防重放记录；离线校验器不能证明签名人独立、私有材料真实或设备确实运行过任何操作。没有合适的审核身份可以保留 awaiting-review，不应临时自签并冒充真机结论。

退出 0 仅表示 review-attested（两方签名与记录一致），不是自动放行；1 为输入/来源无效；2 为 incomplete、synthetic-only 或 awaiting-review；3 为 failure-recorded。所有结果均明确标记未独立验证设备、未证明完整迁移。合成测试只验证工具本身，包括审核分支；即使签名齐全，标记为 synthetic 的回执也不会升级为真机结论。
