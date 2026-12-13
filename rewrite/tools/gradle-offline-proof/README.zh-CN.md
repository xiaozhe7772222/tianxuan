# 0.1.10+11：Gradle 离线配置断点

取证对象 `ac9883508685717e4e490009c24c1fcad10776c1`。现有镜像下，真实工程甚至未进入应用依赖图。**不是 374 件都已证明必需，也不是补 4 件就能出包。** 这里没有产出 APK、重编 AOT、执行签名、安装或真机验收。

## 实际失败：先看 4 个 POM

临时副本从 `tablet_app/android` 请求 `:app:dependencies --configuration releaseRuntimeClasspath`，退出 1。Gradle 将错误定位在 `settings.gradle.kts` 第 20 行的插件块（第 21 行声明 Flutter loader 1.0.0）。配置 Flutter 所含构建的 `:gradle` 项目、解析其构建脚本 `classpath` 时失败；不是运行时类路径已解析，也不是应用声明中有四个同名直接依赖。

均为 `org.jetbrains.kotlin`、版本 `2.3.20`。下面的行号指向 [旧缺件清单](../recover-arm64/missing-018.tsv)，表头为第 1 行；完整哈希、定位和字节数以该清单及[历史镜像](../../build-evidence/ide-preview-a2a50c6/mirror.sha256.tsv)为准。

| 构件 | POM 字节 | 旧清单行 | 当前观察 |
| --- | ---: | ---: | --- |
| kotlin-stdlib | 2,301 | 175 | 构建脚本及 Kotlin DSL 插件 |
| kotlin-gradle-plugin | 11,929 | 40 | JVM 标记及 Kotlin DSL 各报一次，去重为一件 |
| kotlin-gradle-plugins-bom | 4,606 | 52 | 已有 kotlin-gradle-plugin-api 的 POM 第 35–41 行导入此 BOM；原来未证实的一项 |
| kotlin-sam-with-receiver | 2,963 | 86 | Kotlin DSL 插件 |
| 合计 | 21,799 | | 仅限这次最先观察到的缺失 POM |

[实际错误摘录](actual-configuration.txt)保留隔离及仓库标记、完整 Where 到 Try 之前的失败段和最终状态，去掉通用欢迎页、提示和空白段，将路径归一为 `<WORK>`、`<MIRROR>`。五处缺失各打印四个本地 POM 位置；末尾一条同因折叠不另计。Kotlin DSL 6.5.7 与 Kotlin JVM 2.2.20 标记能走到下一层，不能把旧环境最早的标记问题当成本次断点。

## 独立诊断，不冒充应用构建

另开干净目录，用 [resolver](resolver/build.gradle) 内置 `java-base` 的 JVM 属性兼容规则，四组 detached configuration 分开解析，不执行第三方插件。前三组用 Java runtime，末组为 Java API；标记组设 JVM 21、插件 API 9.5.0，Flutter 依赖组设 JVM 11。根请求见 [evidence.json](evidence.json)，依据应用 settings 第 22–23 行及 Flutter 工具的 gradle/build.gradle.kts 第 11、54、59–67 行。应用 AGP 9.3.1 和 Flutter 默认 compileOnly AGP 9.1.1 不合并；诊断没有模拟所有约束、变体、插件替换与应用代码。

- `included-markers` 6 条未解析边，对应上述 4 个坐标。`app-markers` 56 条、`flutter-implementation` 2 条、`flutter-compile` 6 条。每组在 `resolutionResult` 广度遍历（同组件只展开一次）及宽容 `artifactView` 都观察到相同的终端坐标集；两者的次数不能相加。最后显式报错，退出 1。
- [70 条边](diagnostic-edges.tsv)分别保留来源链、请求、尝试版本、解析不出的已有 POM、终端缺件及搜索记录。路径仅为每个已展开组件的首条来源，不穷举所有可能路径。标记组中 kotlin-gradle-plugin 的 2.2.20→2.3.20 和 2.2.10→2.4.20 都是本次尝试，不能当成功选版。未输出位置标 omitted；同一坐标任一条明确打印四处搜索才算有位置。
- 24 个不同终端中 23 个打印过搜索位置。另一个 `org.sonatype.oss:oss-parent:9` 只报找不到，未给搜索位置。镜像中已固定的 `com.google.guava:guava-parent:26.0-android` 第 7–11 行确有此父声明，不据此补写 Gradle 输出。

[逐坐标索引](missing-by-coordinate.tsv)将 167 个坐标映回旧清单全部 374 行（含 5 件 test-fixtures JAR）。`prior*Line` 为空仅代表旧缺件表中没有该后缀。`pomTier` 单列 POM，`otherTier` 只适用于同一行非 POM。`probeGroups` 为 `-` 表示没有成为本次诊断的终端缺件。

| 层级 | 文件 | 字节 | 证据上限 |
| --- | ---: | ---: | --- |
| actual-pom | 4 | 21,799 | 当前真实工程配置失败 |
| probe-only-pom | 19 | 86,459 | 仅诊断中直接看到搜索位置 |
| probe-parent-no-locations | 1 | 6,569 | 仅诊断终端错误及父声明 |
| same-coordinate-other | 26 | 90,727,947 | 同坐标其余文件，未证必需 |
| different-version | 6 | 47,332,560 | 旧表有静态依据但诊断尝试了另一版本 |
| unproven | 318 | 58,604,135 | 本轮无进一步依据 |

## 复核和边界

当前目录运行，Python 3 标准库，不执行 Gradle、不下载：

```sh
sha256sum -c FILES.sha256
python3 -I -B verify.py
python3 -I -B test_verify.py
```

核对固定 [0.1.10 回执](../../build-attempts/ide-preview-ac98835/RECEIPTS.sha256)、镜像账本、旧缺件表、公开摘录与逐项索引。可选 `--mirror <镜像根目录>` 复核两个**已有** POM 的哈希和导入/父声明，并非全镜像复验。若持有原始本地目录，`--raw <四轮记录的父目录>` 检查四个退出码和日志哈希，并从两个最终日志重算摘录与 70 条边；原始日志不发布。静态复核不是重新执行 Gradle，摘要不能代替独立重跑。

环境与取证方法：

1. 逐文件核对 273 项产品输入、40 项 Flutter 插件输入、Gradle 9.5.0、Temurin 21.0.13.1+2 归档、旧 1,095 件镜像清单。仅有 721 件：google 363、central 350、plugin 4、flutter 4；无额外镜像输入。生产源码及 0.1.10 的 AOT 中间封套不作修改。
2. 为真实工程复制完整产品输入及 Flutter 插件目录，另取 engine.stamp、engine.realm、flutter.version.json；临时 local.properties 仅指定 SDK、隔离的插件副本及 versionCode 11 / versionName 0.1.10。该副本只供配置阶段，不能拿来证明完整构建。诊断工程只复制 resolver 下两文件，任务为 `diagnose`。
3. 每轮独立用户和网络命名空间，确认网络与外层不同且仅 lo；全新 HOME、Gradle 用户目录、临时目录，独立 Android 用户目录。未调用 wrapper 或外网；直接使用已核对的 Gradle，绑定本地 JDK。固定 `TX_VERIFIED_MIRROR` 和 [初始化脚本](verified.init.gradle)，将已知仓库映射到限定的四个文件目录；未伪造 POM、替换版本、跳过签名验证、确认许可或试图绕过网络限制。仅靠该脚本不能代替独立网络隔离。
4. 共同选项：`--offline --console=plain --no-daemon --no-scan --no-watch-fs --max-workers=1 --no-build-cache --no-configuration-cache --no-problems-report --warning-mode=summary`，显式 `--gradle-user-home` 和 `--init-script`；关闭 JVM 自动搜索与下载并只指定所核 JDK，`-Pandroid.builder.sdkDownload=false -Ptarget-platform=android-arm64`。单次 JVM 设置 `-Xmx1024m -XX:MaxMetaspaceSize=512m -XX:ActiveProcessorCount=2` 及隔离 user.home、java.io.tmpdir。退出后核对镜像输入、源码及无 APK、AAB 或签名库产物。
5. 四轮分别退出 1。首个工程尝试被早期仓库类型守卫拦下，后改为核验 Gradle 内部包装的文件仓库描述；首个诊断缺 JVM 兼容规则与完整失败链。两次探索不计入缺件结论。归档的是后两种最终脚本及对应的实际证据，不将失败解释为成功。

后续仅在能合法取得并逐字节核对缺件后，另开空缓存重跑工程配置。即使配置通过，也需检验实际依赖图、编译、R8、lint、打包、签名身份以及独立设备验收；这里没有给出最小依赖集或已可安装的结论。
