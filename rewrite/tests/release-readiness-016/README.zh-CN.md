# 从 v0.46.0 到 0.1.6：正式替换还缺什么

**结论：0.1.6 是可独立核对的 IDE 预览，不能作为 v0.46.0 的原位更新。** 本次只复核已存在的两个 ARM64 归档，不构建、不安装、不查询线上发行状态。以下判断仅针对这两个固定版本和被核对的源码，不等同于当前设备安装状态。

## 三个可验收里程碑

| 优先级 | 可交付结果 | 验收条件与当前阻塞 |
| --- | --- | --- |
| 1. 分开发行渠道和升级身份 | 预览与稳定清单各自只交付本渠道的 APK；正式候选由经授权的发行流程独立签发。 | 保留 `.rewrite` 并行安装，不把它改名当正式包。以 v0.46.0 的更新检查逐一验证同包名、相同现用签名集合、版本码严格大于 62、版本名新于 0.46.0。正式签名指纹须与发行方独立批准的固定值核对，版本、标签、说明、清单、摘要及下载成品一致。错误包、旧码、错签、歧义资产均有拒绝或安全回退记录。**当前上述四项身份或版本条件均不满足。** |
| 2. 接通正式启动、数据与运行时 | 在不触碰用户资料的独立副本上，验证首次进入、旧数据升级、崩溃恢复、权限拒绝、回调和持久工作区。 | 用已授权的合成旧库和项目验证冷启动、热启动、进程重建后文件及状态保持，升级中断能恢复；工作流点击只导航、不执行，审批中的任务保持冻结，不重放不可重复副作用。逐项核实所需服务、网络、模型、工具、终端和 WebChat 的实际调用与拒绝路径。**当前只创建临时示例；无旧库升级、生产启动或外部运行时闭环。** |
| 3. 在同一最终归档上验机、验退路 | 留存绑定版本、完整摘要、签名、ABI 和环境的设备回执，以及数据恢复演练。 | 在专用测试状态验证全新安装、从正式基线升级、拒绝安装、冷启动、旋转分屏、软键盘组合、查找和显式保存后重开。分别验证 4 KiB 与 16 KiB 环境的真实原生加载、PTY 和所选后端。锁屏、失焦、目标不唯一即停。失败时能靠已验证的备份与恢复流程保全数据，不能假设低版本可直接覆盖。**当前无此正式候选或整套实测；旧版回执不继承。** |

三项是发布阻塞条件，不是以三个冒烟测试代替全模块验收。完整替换还要关闭原功能清单的每项缺口，或由维护者明确批准变更范围。

## 原包与预览究竟差在哪里

| 本次直接复核 | v0.46.0（`4fd6a503b33ec1888824957bfdbbd71735716024`） | 预览 0.1.6（`a99442fafe6ebd22ba3c7df84490cd64cc01891f`） |
| --- | --- | --- |
| 身份 | `top.wkbin.tianxuan`，0.46.0（62），天玄 | `top.wkbin.tianxuan.rewrite`，0.1.6（7），天玄 · 重写预览 |
| 字节数、SHA-256 | 38,072,203；`c1a788a4bf3aff927735b262172765fbfa095c6d932739900baf3c790b073061` | 17,975,050；`5499c69268a147d1e357f483eafa890fc7fc911a9b044c6732c4045f7f259aa2` |
| Build Tools 37.0.0 实际验签 | 通过，1 个签名者，v3 验证为真；证书 SHA-256 `df6311da433ecb52767d7c6201530eb21fcba47dbd1e6884af32486596768519` | 通过，1 个签名者，v2 验证为真；预览证书 SHA-256 `82564fbb047170aed38fc26c491b7fda847cfecb621ca21b4cc8c149c99e7250` |
| 应用 / 启动器 | TianXuanApplication → MainActivity，singleTask；另有 MCP 回调 | android.app.Application → FlutterActivity，singleTop，空 taskAffinity；没有该回调 |
| 合并清单 | uses-permission / activity / provider / service / receiver = 21 / 3 / 4 / 15 / 9 | 1 / 1 / 1 / 0 / 1；唯一使用的权限是包内动态接收器签名权限，release 不声明 INTERNET |
| 原生库 | 10 个 ARM64 库，ZIP 中压缩，extractNativeLibs=true；libtermux.so 有两个 4 KiB LOAD | 3 个 ARM64 库，ZIP 中不压缩，extractNativeLibs=false；所有 LOAD 至少 16 KiB |

本轮在[原先差异表](../preview-gaps/README.zh-CN.md)外补验两个成品的签名。**阻塞的是签名身份不同，不是单纯 v2/v3 编号不同。** 旧包实测指纹不等同于独立批准的生产签名配置，也不证明签名权限可用。两份归档的 `zipalign -c -P 16 4` 均返回 0；容器对齐不能排除 ELF 段问题，原生库存在也不能证明 JNI 实际绑定。

### 启动与声明按用途验收，不按数量补齐

- **必须恢复的用户结果。** 旧 `MainActivity.kt:107–191,315–397` 等引导状态加载后分流到首次引导或主导航，处理新 Intent、MCP 回调、日志导航和通知授权后运行服务；`WorkflowLaunchReceipt.kt:19–62` 区分历史重建与新点击。旧 `TianXuanApplication.kt:49–53,80–172` 避免在隔离进程初始化主应用，并处理依赖、崩溃、恢复、技能、MCP、通知、工作流和调度。需要等价行为及失败测试，不要求照搬 Kotlin 类或 singleTask 本身。v0.46.0 发布说明里的模型列表错误脱敏、限长与取消，及崩溃报告导出前再净化、失败不公开原文，也不能因新入口尚未接入而视作通过。
- **功能需要时才声明。** 旧主清单 `app/src/main/AndroidManifest.xml:5–50,52–100,101–184` 只有 18 项 uses-permission、8 个服务；上表是合并结果。保留旧内置更新时需验证安装文件提供器、临时只读授权与用户确认；保留 MCP 时验证受限回调、会话绑定、拒绝与重复输入；保留后台能力时验证通知、前台服务类型、终止与重启。广泛存储、安装能力、应用枚举、无障碍、悬浮、系统设置、跨进程和特权能力应逐项说明必要性与拒绝路径，不因设备有 Root 就视为已授权。合并新增项不擅自归因。
- **刻意排除。** 预览 `tablet_app/lib/main.dart:8–24,60–64,103` 只探测任务策略、创建独立示例、装配 IDE；`fixture_workspace.dart:17–29` 每次创建新临时目录。没有真实项目、运行时后端、模型服务、WebChat 或正式自动更新接线。未见旧 WebChat 或独立三件套的同路径、同摘要条目，也未找到旧 `assets/release_notes.md`；原包该文件与标签内发行说明逐字节一致。禁止把试验分支、标签可见或示例计数当作正式行为。
- **预览临时策略。** 旧 `gradle.properties:21–33` 和 `app/build.gradle.kts:78–93,168–210` 固定版本来源、ABI、条件签名和旧式 JNI 提取方式；PRoot loader 保留符号。新 `tablet_app/android/app/build.gradle.kts:7–45` 取 Flutter 版本，release 仍用 debug 签名。双方 minSdk 29、targetSdk 37、源码 compileSdk 37.1、NDK 30.0.15729638、Java 17；Gradle/AGP 从 9.8.1/9.4.1 到 9.5.0/9.3.1。旧源码 minify=false，预览执行 R8。不能把提取型运行载荷简单视为普通 JNI 库，也不能用工具版本相近证明功能相同。
- **新增但仍待验机。** 0.1.4→0.1.5→0.1.6 的 21 个 Android 源文件、应用 lib/test/diagnostics、应用锁与两棵 Rust 树摘要不变；相邻两版各自只有编译清单与 libapp.so 两个 ZIP 成员摘要变化。014 与 016 的 aapt2 清单仅版本名、码两行不同。016 收入明亮词法器和着色控制器，[248 项离线测试](../../build-evidence/ide-preview-a99442f/test-results.tsv)保留上一版 190 项。状态文字、控件测试、归档字节、真机可见颜色分开记；无障碍树不足以证明颜色。只用受控示例目视或脱敏裁剪复核，不收集用户材料。

## 旧客户端的升级边界

在 v0.46.0 的 `core/network/src/main/java/top/wkbin/tianxuan/core/network/` 下：

- `UpdateManifestParser.kt:21–62,89–104` 按标签分段比较版本，选 APK 时排除 unsigned 和无效地址。**唯一合格 APK** 直接入选；多包时只认唯一的 `TianXuan-arm64-v<版本>.apk`（忽略大小写）。稳定 CI `.github/workflows/release.yml:86` 生成的却是 `TianXuan-v<版本>-arm64.apk`。若它和一个预览包同列且没有旧优先名，直接下载候选为空，保留发布页；这不是对现网资产的推断。自建 `ops/gen-manifest.sh:57–77` 又是按目录排序选第一个 APK。**每个稳定版本目录及面向旧客户端的稳定清单只放一个有效正式 APK，预览单独分流。**
- `UpdateTransfer.kt:40–104` 校验可用更新、体积、按需摘要和取消，再交给 `UpdateApkIdentity.kt:18–57` 核对当前包名、非空现用签名集合、严格递增版本码、清单提供的版本码、名称和非空 ARM64 库。单独通过资产名筛选不能证明可安装。`AppUpdateManager.kt:112–147` 的成功只代表打开系统确认页。
- `.github/workflows/release.yml:36–103` 还规定说明、架构检查、单 APK、签名前后对齐、批准证书匹配及配套摘要、源码提交和说明；`ops/verify_signed_release.py:39–88` 严格分开正式、dev、workbench 身份。`.rewrite` 不属于这些渠道。本次未执行正式工作流、访问私钥或 CI 凭据，也未发布。

## 只读复核

Linux、Node 24。脚本复用旧差异表、总账与三版构建回执，不复制另一个全量台账。默认退出 0 表示**确认存在阻塞**，始终不是批准发布。退出 1 表示证据不符。可选参数只读固定本地文件，不联网、无子进程。

```sh
T=rewrite/tests/release-readiness-016
node --test rewrite/tests/preview-gaps/verify.test.mjs "$T/review.test.mjs"
node "$T/review.mjs"
node "$T/review.mjs" --legacy-source "$TAG_SOURCE" --original "$APK_046" --preview "$APK_016" --xml016 "$XML_016"
```

末行验证 18 个旧源码 Git blob、两个归档字节数与摘要，以及外部 `aapt2 dump xmltree "$APK_016" --file AndroidManifest.xml` 的原始标准输出（Build Tools 37.0.0，LF）。旧输出与 [原清单](../preview-gaps/aapt2-legacy.txt)相同。本轮另用 `apksigner verify --verbose --print-certs` 验签、核对公开证书摘要，和 `zipalign -c -P 16 4` 核对两份包，Node 程序本身不代行这些工具。测试只模拟稳定数字版本、单签和已通过地址条件的合成 ASCII 资产名，不宣称执行旧 Kotlin 客户端或 Android 安装器。
