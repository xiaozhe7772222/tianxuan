# 0.1.4：启动、构建和 WebChat 还缺哪些证据

[未覆盖项清单](preview-gaps.json) 对照原发行版 v0.46.0（`4fd6a50`）与独立 IDE 预览 0.1.4（`11eac7c`）。**这是静态差异与验收缺口，不是完整迁移率或新真机结果。** 预览可独立安装的包身份、可执行逻辑、已在设备发生的操作是三种不同证据。当前快照不含 0.1.4 的实际设备步骤。不要为补齐差异而把旧应用的签名、权限、服务或依赖全部搬入新包。

## 先查什么

- **启动**：两边都有 MAIN/LAUNCHER。原包是 TianXuanApplication + MainActivity（singleTask），预览是 android.app.Application + FlutterActivity（singleTop）。原包的 MCP 回调、工作流导航、首次引导、进程恢复不是 IDE 入口的同义词。用 `startup.rows` 的 54 个检查点定位三个旧文件的行号、相邻新入口、具体缺证及下一检查。比如 `interrupted-session` 与 `workflow-redelivery` 不会因策略函数可加载自动通过。
- **配置**：`buildAxes` 的 27 行按来源拆分。minSdk 29、targetSdk 37、compileSdk 37 在两份成品清单可见；minor 1、NDK 与 Java 声明另看源码。原包与本次预览的 Gradle、AGP 和 Kotlin 声明并不相同。预览设置中 Kotlin 插件为 apply false，不能据此认定实际编译器。空值表示对应文件没给出该设置，不推算默认值。
- **原生库**：原包内 10 个 ARM64 原生条目中 5 个与源码树 JNI 库、1 个与仓库内 AAR 成员同摘要；其余 4 个来源在本表未定。29 段 LOAD 有 2 段仅 4 KiB，均在 libtermux.so。NativePty 的 7 条具名 JNI 短名与原包导出不合，**未断言实际加载或绑定结果**。预览只有 libapp、libflutter、Rust 策略桥 3 个库；原始输入和去符号后摘要分别列出。8×8 策略来自源码测试向量，启动只查询两条且有短路，不是 PTY、Root、chroot 或 16 KiB 真机回执。
- **WebChat**：旧包内 HTML、JS、CSS 与原树三件套逐字节一致。独立 TypeScript 分支 `878b6f1` 的新三件套分别匹配现存的两份 dist 输出。五版预览中没有 `assets/webchat/` 路径、HTML/JS/MJS/CSS 扩展名或任何一套三件的同摘要条目。仅限已记录的 ZIP 名称和解压内容，不排除改名且转换过的实现。`webchat.routes` 按 15 个客户端调用区分旧处理器实际读取的字段、成功响应字段和下一检查。例：读取时客户端的 maxChars=64000 在对应处理器中没有被读取；不能由此承诺截断。这里不启动服务器，也没有真实配对或网络测试。
- **设备**：`history` 逐版绑定源码、整包大小和摘要、编译清单摘要、原生条目和历史观察。0.1.0 限于安装、冷启动和同一进程内的隔离示例编辑/保存/关闭/回读；0.1.1 限于升级、冷启动和快速打开入口，失焦后停止。未继承 0.1.0 的保存结果。0.1.2 至 0.1.4 在这些资料中没有设备验收记录。另一次独立 chroot 探测不计作应用证据。`device014.requiredSteps` 是[已有合成契约](../tablet-014/README.zh-CN.md)要求的 18 步，`observedSteps` 是空数组。关屏、锁屏、其他应用前台、焦点或身份不清都不输入。示例次数不等于生产权限。

## 怎样读机器清单

- `baseline` 锚定 1,860 文件总账的提交、Git 树和精确字节摘要，只列 70 个相邻原始 blob，不重复更新总账。原 APK 为 38,072,203 字节、SHA-256 `c1a788a4bf3aff927735b262172765fbfa095c6d932739900baf3c790b073061`。本次未验原包签名。
- `target` 锚定 0.1.4 四棵源树：tablet_app 44、Flutter UI 57、Rust agent-core 9、android-bridge 3。[输入门](../preview-inputs/README.zh-CN.md)只判源一致。113 项中本表关联 46 项：17 个编译器报告的项目 AOT 输入、17 个 Android 配置与资源、7 个 Rust 源码/配置、2 个 Node 工具、1 份状态向量和 2 份历史设备记录。工具、声明、测试、记录不是 APK 里的独立产品功能。没有把其他分支的 runtime-core 或 WebChat 算入四棵树。0.1.4 另有 [148 项离线通过记录](../../build-evidence/ide-preview-11eac7c/test-results.tsv)。
- `android.rows` 按声明角色归并。左右依次为原源码、原编译、预览主源码、预览编译。源码空数组表示所列清单中未见，编译空值表示该键未见。查询意图按 action 和数据值、启动 Activity 按 LAUNCHER 角色、其余有名组件按具体名称；包内相对类名前补原包名。嵌套字段使用同标签从 1 开始的序号。源树单列 debug/profile；二者声明 INTERNET，不进入本次 release。各资源 XML 在 `resourceFields`，只列源字段，不跨包解释资源 ID。
- 原主清单仅 18 个 uses-permission 和 8 个 service；原包合并后为 21 和 15，预览包为 1 和 0。原编译清单 105 个元素 209 个属性；预览 29 个元素 54 个属性。归并后 69 个键：57 仅原包、4 仅预览、4 双方字段不完全相同、4 字面相同。**相同只指字面相等；缺声明也不自动判定功能失败。** 合并新增项不猜所属插件。每条 `nextCheck` 在 `nextChecks` 下解释。
- `webchat.sources` 固定独立分支 35 个源码/测试/配置/检查器与 3 个 Android 资源，排除说明和独立台账。相对旧 Git blob 新增 15、原样 15、变更 8；被替换的旧脚本和样式用 `assets` 对照。`dto` 列出两份 types.ts 的 14 个接口和 4 个别名、旧 Kotlin 网关的 3 个数据类。Conversation 在分支新增可选 workspace。客户端方法不是旧服务器对 HTTP 动词的强制声明；字段列不含共同认证和传输头，也不存认证值。事件表只收该旧服务文件内的字面广播，不把监听名字等同于实际事件。

## 离线复核

在仓库根目录用 Node 24 执行，无第三方依赖。检查器不会联网、读取 Git 配置、启动子进程、打开设备、构建或签名。需保留 [build-evidence](../../build-evidence/) 五份记录及同分支 [0.1.4 契约](../tablet-014/contract.mjs) 的原始字节。

```sh
node rewrite/tests/preview-gaps/verify.mjs
node --test rewrite/tests/preview-gaps/verify.test.mjs
```

默认检查快照精确摘要、双份 aapt2 输出的所有属性、已有回执中所用文件及契约，不会自动查找 APK 或其他分支。输出 `archivesChecked: []`、源文件实际校验数为 0。可另提供稳定的本地只读快照，以下选项互相独立，路径不得为符号链接；目标应没有并发写者。

```sh
node rewrite/tests/preview-gaps/verify.mjs \
  --ledger "$TRACKED_PATHS_JSON" --legacy-source "$V046_SOURCE" \
  --preview-source "$SOURCE_11EAC7C" --webchat-source "$SOURCE_878B6F1" \
  --apk v0.46.0 "$RELEASE_APK" --apk 0.1.0 "$APK_010" --apk 0.1.1 "$APK_011" \
  --apk 0.1.2 "$APK_012" --apk 0.1.3 "$APK_013" --apk 0.1.4 "$APK_014"
```

`--ledger` 检查总账原字节、身份与 70 条映射。`--*-source` 只按表内固定相对路径验证字节数、SHA-256 和 Git blob，不枚举其他文件。`--apk` 只比对整包长度和 SHA-256，不重验签或解包。拒绝任何未知版本、重复参数或错配。仅认可从已审阅提交取得的验证器和摘要；它们不能证明报告原始采集过程可信。

本次在禁网空间以 Node 24.24.0 分别通过默认和所有可选项；用现有五版 APK 只读复核 320 条 ZIP 名称及解压摘要。两份清单输出分别来自 Build Tools 37.0.0 的 `aapt2 dump xmltree "$APK" --file AndroidManifest.xml`，可对同摘要原件复核 [原包](aapt2-legacy.txt) 与 [预览](aapt2-014.txt)。既有 [四版构建链](../preview-chain/README.zh-CN.md) 和 [0.1.4 构建记录](../../build-evidence/ide-preview-11eac7c/README.zh-CN.md) 仍是原始证据。30 项离线测试全通过，含 24 份直接依赖逐份单字节篡改、跨版本错配、调试权限、JNI、未入包资源和伪设备结果等反例。没有修改这些证据、重新编包或新增设备操作。
