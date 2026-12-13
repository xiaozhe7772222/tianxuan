# 天玄 · 独立 IDE 预览真机回执

**当前没有平板实测结果。** 这里提供 22 步、81 个观察点和离线一致性检查。程序不连接 ADB、不安装或启动应用、不采集截图与日志、不运行工具或网络请求。它不替代签名验证、ELF 检查、真实平板或完整迁移验收。

适用范围：以 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/releases/tag/v0.46.0) 为基线，独立包 `top.wkbin.tianxuan.rewrite`，Android API 29+、arm64-v8a、隔离示例项目。只验证现有 Rust 任务策略桥与亮色 IDE 预览。现有正式应用、用户工作区、凭据、系统设置均不属于测试对象。本路径不用 root；拥有 root 不代表应默认使用。若需要其他权限或安装会覆盖既有数据，停止并记录阻塞。

## 先在云端固定候选包

1. 记录本次实际构建的 40 位 Git commit，而非 PR 编号或基线标签。先核对 Cargo.lock、pubspec.lock、Flutter/Dart、JDK、Android SDK/NDK 和 Rust 精确版本。Rust Android 目标为 [aarch64-linux-android](https://doc.rust-lang.org/rustc/platform-support/android.html)，Android ABI 是 arm64-v8a。原项目工具链不是新 Flutter 工程已通过的证明。
2. 对**最终签名后的 APK** 运行既有的 native/ELF 检查，以及 [apksigner verify --verbose --print-certs](https://developer.android.com/tools/apksigner)、[apkanalyzer manifest](https://developer.android.com/tools/apkanalyzer)、[zipalign -v -c -P 16 4](https://developer.android.com/guide/practices/page-sizes)。核对包名、版本、签名者 SHA-256、min/target SDK、调试属性和权限，不提交签名文件或密码。Android preview 若使用调试证书必须明确标注，不能当作生产升级。
3. 记录最终 APK 的 SHA-256。使用 [Flutter 分 ABI 构建](https://docs.flutter.dev/deployment/android) 时，versionCode 可能偏移，填最终清单中的值。ZIP 对齐和 ELF 通过也不等于已在 16 KiB 设备运行。设备内存页由实测值决定，不能用 APK 检查代填。
4. 不把 `flutter test` 或重新编译的 [Flutter integration_test](https://docs.flutter.dev/testing/integration-tests) 结果填作原签名候选包实测。若集成测试产生另一 APK，必须另开一份记录，写它自己的 hash、签名与版本。

## 执行顺序

本目录使用 Node.js 22+。保持原始回执与截图在私有测试目录，不提交到仓库。模板默认每项都是 not-run。

```sh
node --test tablet-trace.test.mjs
node tablet-trace.mjs plan
node tablet-trace.mjs template > "$PRIVATE_DIR/trace.json"
node tablet-trace.mjs check "$PRIVATE_DIR/trace.json"
# 填入 candidate 后必须传同一份 APK 文件：
node tablet-trace.mjs check "$PRIVATE_DIR/trace.json" "$CANDIDATE_APK"
```

按 plan 中的 id 顺序执行，等待可见状态而不是盲点坐标或硬编码延迟。不得修改个人文档、开放本地网络、自动批准系统提示、读取未授权日志、清除已有应用数据或操作其他应用。只用合成标记 `TX-预览-42-🌙`、`DISCARD-ONLY`、`SAVE-CLOSE`、`BACK-ONLY`。每次实际失败保存最小化的复现步骤，记录失败点、当前构建和屏幕条件，再从修复后的新候选包重测；不要覆盖前一轮证据。

| 区段 | 判定入口与约束 |
|---|---|
| install、launch | 只对已确认的目标平板和独立包操作。读取最终安装包标识和摘要回执；首屏应同时出现“示例工作区”和“迁移预览 · 仅操作隔离示例 · Rust 任务策略已加载”。桥仅检测 ABI 1 与两项状态转换，不等于 Agent 已接通。 |
| tree、open、draft、cancel-close、switch | 核对根目录仅有 src、README.md，子目录为 main.rs；同一路径只能打开一个标签。输入合成标记后确认有未保存提示；取消关闭必须保留整个草稿。 |
| rotate、resume | 记录实际横屏和竖屏各一次；切后台再回来确认同一进程。进程重建不等于普通恢复，不能用新示例替代原草稿。 |
| save、reopen、discard、save-close、system-back | 读回保存后的文件，分别验取消、放弃、保存并关闭及系统返回拦截。只验同一进程内重新打开文件；此预览每次冷启动创建临时示例，不能声称跨进程或工程级持久化。 |
| wide、medium、compact、ime | 读取 SafeArea 内布局可用 dp，不能拿物理像素、设备广告分辨率或推算值替代。宽度 ≥840 展示文件树与编辑器；600 至不足 840 是纵向导航；不足 600 且高度 ≥280、无软键盘时底栏切换，窄窗输入法打开用菜单。对话、终端、浏览器、变更未注入时不可出现虚假工具入口。 |
| keyboard、empty、focus、finish | 真实 Ctrl+S 需实体键盘；没有就记阻塞。仅清空示例文件，对照读回空串；隐藏面板应退出触摸、焦点和读屏树。核查本次候选包的闪退、ANR、越界及额外权限。 |

Flutter 集成定位可用 `ide.file.README.md`、`ide.file.src`、`ide.file.src/main.rs`、`ide.tab.README.md`、`ide.text`、`ide.save`、`ide.close`、`ide.panel.files`、`ide.panel.editor`；如需跨 Android 窗口观察，使用实际可见的无障碍标签“刷新目录”“上一级”“关闭当前文件”“继续编辑”“保存并关闭”“收起文件栏”“展开文件栏”“切换面板”。Flutter ValueKey 不等于 Android resource-id。找不到唯一目标时停止，不猜坐标。只有应用内状态变化不能证明落盘，必须关标签后重开。

## 回执字段

禁止填写真实设备序列号、私人路径、用户文本、令牌、原始日志和截图。检查器仅允许下列结构；未列出的键会导致拒绝。

- `schema`、`baseline`、`package` 保持模板值。`kind` 为 not-recorded / synthetic / physical-tablet；只有真实平板观察才能标 physical-tablet。
- `candidate` 为 `{commit,identity}`。identity 为 `{package,versionName,versionCode,signerSha256,apkSha256}`；versionCode 为正整数，摘要为 64 位小写十六进制。命令行的候选 APK 会被重新计算摘要。
- `installed` 是单独读取的设备端同结构 identity，不是照抄 candidate。仅适用于单个已签名 APK；若无法读取相同交付物的摘要、证书或版本，不得填猜测值。安装失败时可为 null。
- `device` 为 `{sdk,abi,pageBytes,rootUsed,testData}`，其中 abi 固定 arm64-v8a，pageBytes 为实际的 4096 或 16384，rootUsed 为 false，testData 为 isolated-example。未连接时保留 null。
- 每条 `steps` 保留 id，不可增删或换序。真正执行后填 UTC 时间 `timeUtc`（含 3 位毫秒，以 Z 结尾）、非重复 `proofSha256`（该步私有证据的 SHA-256）、`source`、`windowDp`、`checks`。source 取 manual / flutter-integration / ui-automator；安装取 package-check，窗口填 null；其他已观察项填 `{width,height}`。checks 是以 plan 中本步检查原句为键、观察结果为值的对象。证据保存在授权测试环境，由操作人另行核对；检查器不会读取私有证据或证明哈希对应某张真实截图。
- `not-run`：没有执行，其他观察字段均为 null。`blocked`：仅填 timeUtc 和 BLOCKERS 中的 reason，其余观察字段为 null。`failed`：reason 取 FAULTS，至少一项 false，因失败无法判断的项用 null。`observed`：每项实际观察为 true，reason 为 null。枚举见 tablet-plan.mjs。
- 校验退出码：0 是记录一致；1 是结构或身份不一致；2 是未完成、被阻塞或仅合成；3 是已记录真实或合成失败。即使返回 0，`independentlyVerifiedDevice` 与 `fullParity` 也始终为 false。工具只验证字段、步骤、状态、阈值和候选文件摘要；不把手填记录自动升级成设备取证。

## 不在本次预览结论内

完整产品仍须把旧版 49 个路由、14 个载荷字段、四个独立返回栈、通知去重、真实用户工程授权、数据库迁移、PRoot/PTY、工具审批、模型及向量、Git、构建、工作流、权限和恢复逐项映射并实测。接入工具面板后再验证有文件树时整窗 960dp 附近的分栏切换，缺少工具时不应假装通过。外部并发冲突、保存过程中再次编辑、超限文本、异常编码、链接越界等也需要额外的可控文件后端和故障注入，不能在用户工程上制造故障。
