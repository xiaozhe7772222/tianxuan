# 0.1.6 单文件选择：离线 Android 边界合同

**这是审阅测试，不是系统选择器或 APK 功能。** 输入全是合成 URI 观测、字节和活动实例。
运行了 Flutter 的真实 Dart 和 JVM 编解码器；未调用 Android Activity、ContentResolver、
设备、系统授权或真实项目文件。没有生产通道注册、可执行命令、模型调用或写出接口。
请求身份只防止结果串轮，不是权限凭据。

- `android_picker.dart`：选择计划、模拟活动回调、一次性读取门、严格封包和解包。
- `android_picker_test.dart`：合成回调、拒绝、撤销、边界字节、两端编码以及 0.1.6 工作台。
- `AndroidPickerCodecTest.java`：仅在审阅目录运行的 JVM 测试驱动。编译时核对 SDK 常量，
  运行时只用 Flutter 官方 JVM codec 和内存数据。不是应用源码，不提交 jar、class 或 SDK。
- `rebase-016.patch`：只应用到临时副本。复用前一检查点的视图补丁，不复用其 0.1.5 控制器。
  如下方步骤所示，另对**测试副本**的 `single_file.dart` 加入取消及活动性检查。

## 固定输入与实际缺口

应用源 `a99442fafe6ebd22ba3c7df84490cd64cc01891f`。`tablet_app` 树
`6d969d8b96e1d297f6f7693b76e58ee685ec5d05`；UI 树
`63b426839d1f91108dd00d294c9dacc7bd3f1527`（导出后逐个核对 78 个 blob）。
`tablet_app/android` 树 `b31797c6cb8eb0163bbfc656a244288718eddd88` 与
`tablet_app/lib` 树 `7328d2943b966b0faefb936333d2cce47bdc2f70` 均与 0.1.5 相同。
旧版 v0.46.0 的导入、持久授权、相对路径编辑和严格读取依据，以及 0.1.5 差异见
[前一份审阅](../single_file_review/README.zh-CN.md)，输入固定为 `00c01eca50bf0a30207ce60990af78172d74a4de`。

| 应用源（`tablet_app/` 下） | 核实事项 |
| --- | --- |
| `pubspec.yaml:4–16`、`pubspec.lock` | 0.1.6+7，未引入文档选择插件。 |
| `android/settings.gradle.kts:20–26`、`android/gradle/wrapper/gradle-wrapper.properties:5–7` | Flutter loader 1.0.0，AGP 9.3.1、Kotlin 插件 2.4.20 均在 settings 中声明，Gradle 9.5.0。声明不等于应用该插件。 |
| `android/app/build.gradle.kts:1–32,43–50`、`android/gradle.properties:2–6` | Android application + Flutter Gradle plugin，compileSdk 37.1、minSdk 29、targetSdk 37、Java/JVM 17，包名 `top.wkbin.tianxuan.rewrite`。未把任何测试驱动添加到 Gradle。 |
| `android/app/src/main/AndroidManifest.xml:7–28,35–45` | 启动类是原始 FlutterActivity，PROCESS_TEXT 查询不构成选文件回调。主源没有自定义 Activity；debug/profile 的 INTERNET 声明不是选择授权。 |
| `lib/main.dart:20–23,58–89,102–124`、`lib/task_bridge.dart:4–34` | 仍只有隔离示例、示例计数和任务转换 FFI。不能用单文件成功更新示例计数或项目权限。 |

UI 源以下位于 `flutter/tianxuan_flutter_ui/lib/src/`：

| 文件 | Git blob | 调整 |
| --- | --- | --- |
| `workspace.dart:82–87,206–246` | `68a10bad31f8cd9877bd1571ed43eb87b4c2b657` | 版本已使用 SyntaxEditingController；保留原类型，在只读文档时仅允许与已载正文相同的文本值。保护选择、首次载入，干净文档也拒绝保存。 |
| `syntax_editing.dart:25–43,99–127,148–247` | `1d13a0002b066cf3179f535a60e16e4e84017b94` | final 类，不派生、不换回普通控制器。测试副本仅增加可选正文谓词；保留高亮、组合与异步过期逻辑。 |
| `ide_shell.dart:176–181,249–258` | `1219764fad0911dbd2dad152de648ea0ab37a407` | 现有工作台跟随已就绪控制器，不修改。 |
| `editor_viewport.dart:69–77,132–146,345–372` | `8b144c2e2dc46d25b6121ed12604558f6ec9255a` | 仍使用已有高亮状态、菜单和重绘；前一检查点的只读正文与复制/全选菜单补丁应用到副本。 |
| `workspace_views.dart:287–288,346–365,390–403` | `700f2817cad50212628c7182d34ec7c3f63352e6` | 复用审阅补丁，移除只读状态的触控保存和 Ctrl/Cmd+S 绑定。 |

## Android 输入与生命周期

1. 绑定活动不发起选择。`SingleFileButton` 的显式手势是界面入口，单个未结请求，
   计划固定为 `ACTION_GET_CONTENT`、`CATEGORY_OPENABLE`、`text/*`、
   `EXTRA_LOCAL_ONLY=true`、`EXTRA_ALLOW_MULTIPLE=false`、发出 flags=0。
   不发起目录、写入、持久授权或出站权限授予。这里核验的是**计划**，不是系统是否遵循。
2. 只消费当前活动对象对应、请求号相同、尚未领取且工作台仍有效的首次回调。
   `RESULT_CANCELED=0` 时即使夹带数据也不打开；只有 `RESULT_OK=-1` 才核对候选输入。
   错误活动、旧编号和重复回调不能替换或取消新的请求。模型在实例生命周期内不重用请求号；
   同一模拟宿主重新绑定会递增活动代号并撤销上轮。计数耗尽时拒绝，不回绕。
3. 合成 `data` 必须为单个有 authority 的 `content` 文档 URI，本轮仅接收
   `/document/<非空 ID>` 形状。不接受凭据、端口、查询、片段、ClipData 或 EXTRA_STREAM。
   另要求确认为文档、非树、可打开、来源本地、明确的 `text/...` 类型，不接目录或通配符。
   **来源确认是独立的模拟观测**；`content`、`LOCAL_ONLY` 和 MIME 均不能证明来源。
   生产实现不能把 Dart URI 形状或来自调用方的布尔值当成 Android 核验结果。
4. 结果 flags 仅接受恰好 `FLAG_GRANT_READ_URI_PERMISSION=1`；
   写 `2`、可持久 `64`、前缀 `128`、其他位、无标志或未知均拒绝。
   可持久标志不等于已经持久化；本次故意采取更窄子集，真实提供方可能被拒绝。不保存或重放 URI。
5. 读取前、等候打开后、分块期间、关闭后与出示前检查轮次。复用此前严格读取逻辑：
   已知 `_size` 先验范围并要求最终一致，未知时仍有界；最多每次 65,536 字节，
   4,194,304 字节后只再请求 1 字节判 EOF。拒绝异常块、读/关闭错误、非严格 UTF-8、NUL。
   保留初始 BOM、换行及空文件。只关闭一次；不承诺能强制中断阻塞的第三方实现。
6. 复现并修正了**测试原型**的一处缺口：原工作台在没有重建通知时失效，
   旧逻辑仍接受回调或在延迟打开后请求数据（两次上限 65,536，非实际字节数）。
   两条 `lost owner` 用例先失败，加入临时有效性回查后通过：前者不打开，后者不读即关闭。
   这个内存回查不能直接跨进程，真实适配器需要明确撤销协议。已显示的文本是快照，不是仍持有 URI 权限。

## 双端封包

只在内存中调用真正的 `StandardMethodCodec`，**没有调用 MethodChannel 或 Android 框架**。
采用小端主机上的标准编码。包内自定义数字使用大端：

| 项 | 字段 |
| --- | --- |
| 方法 | 固定 `selectedText.read.v1`。参数为 7 字节的 Uint8List / byte[]，不含 URI、文件名、路径或选择参数。 |
| 参数 | 版本 1（1 字节），活动代号（无符号 32 位，非零），请求号（无符号 16 位，非零）。 |
| 回复 | 成功信封内的字节串：相同 7 字节前缀、1 字节状态、正文。0=文本，1=取消，2=范围拒绝，3=越界，4=非文本，5=长度变化，6=读取失败。非零状态禁止携带正文。 |
| 严格性 | 先检查成功标记、字节串类型、规范长度和精确结尾，再交通用解码器；拒绝未知状态、错误轮次、非规范长度和尾随字节。编码与解码均检查正文限额和编码。 |

Flutter 3.50.3 `message_codecs.dart:308–324,535–568,599–625,638–646` 及回归共同验证：
标准成功解码路径可以读完一个值就返回，故单独校验整个帧的长度。测试包括长度 253/254、
65,535/65,536 和 4 MiB 正文。JVM 逐个编码、回解、逐字节检查压缩表示中的重复字节；
Dart 用相同的 14 个无损向量解码、重编码并逐字节比较。未将合成输入以外的数据写入向量。

本次 SDK 37.1 依据：`android-stubs-src.jar` 中 `Intent.java:59,63,71,128,293,439,454,509,543,592–595`、
`Activity.java:133,392,394`、`ContentResolver.java:60,89,101,157`、`Uri.java:29,32,50,59`、
`DocumentsContract.java:52,55,115`、`OpenableColumns.java:20`。平台 `data/api-versions.xml`
中三参数 `onActivityResult`、`getClipData`、`isDocumentUri`、`isTreeUri` 分别自 API 1、16、19、24 可用。
不依赖 API 35 的四参数回调。Flutter JVM 包中可查到
`ActivityPluginBinding.addActivityResultListener/removeActivityResultListener` 与
`PluginRegistry.ActivityResultListener.onActivityResult(int,int,Intent)`。
这里只核对接口，没注册监听器。

## 离线复跑

从含固定对象的仓库根目录运行。需已有离线 Flutter 3.50.3 / Dart 3.14.3、Android SDK 37.1、
JDK 及 pub 缓存，`ANDROID_HOME` 和 `FLUTTER_ROOT` 为本地绝对路径。
临时根应在工作树外。驱动编译使用 JDK 21 的 `-source 17 -target 17`，产物 class major 61。
本次 JDK 缺少 `--release 17` 配置，会提示未指定对应系统模块路径；不声称验证了 JDK 17 的全部 API 兼容性。

```bash
set -euo pipefail
export GIT_NO_LAZY_FETCH=1 GIT_OPTIONAL_LOCKS=0
base=a99442fafe6ebd22ba3c7df84490cd64cc01891f
prev=00c01eca50bf0a30207ce60990af78172d74a4de
tree=$(git rev-parse "$base:flutter/tianxuan_flutter_ui")
test "$tree" = 63b426839d1f91108dd00d294c9dacc7bd3f1527
r="$PWD/ops/android_single_review"
t=$(mktemp -d)
mkdir -p "$t/ui" "$t/jvm" "$t/old"
git archive "$tree" | tar -x -C "$t/ui"
git ls-tree -r "$tree" | while read -r mode kind hash path; do
  test "$kind" = blob
  test "$(git hash-object "$t/ui/$path")" = "$hash"
done
for f in readonly-ui.patch single_file.dart single_file_test.dart; do
  git show "$prev:ops/single_file_review/$f" > "$t/old/$f"
done
cd "$t/ui"
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then exit 1; fi
cp "$t"/old/single_file{,_test}.dart test/
git apply --check --whitespace=error --exclude=lib/src/workspace.dart "$t/old/readonly-ui.patch"
git apply --exclude=lib/src/workspace.dart "$t/old/readonly-ui.patch"
git apply --check --whitespace=error "$r/rebase-016.patch"
git apply "$r/rebase-016.patch"
cp "$r"/android_picker{,_test}.dart test/
android="$ANDROID_HOME/platforms/android-37.1/android.jar"
flutter="$FLUTTER_ROOT/bin/cache/artifacts/engine/android-arm64-release/flutter.jar"
sha256sum "$android" "$flutter"
java -XX:-UsePerfData -m jdk.compiler/com.sun.tools.javac.Main -source 17 -target 17 \
  -proc:none -encoding UTF-8 -cp "$android:$flutter" -d "$t/jvm" "$r/AndroidPickerCodecTest.java"
java -XX:-UsePerfData -cp "$t/jvm:$flutter" AndroidPickerCodecTest > "$t/vectors.txt"
sed -n '/^request /,/^fill4194304 /p' test/android_picker_test.dart | cmp - "$t/vectors.txt"
dart pub get --offline
sha256sum "$t/vectors.txt" pubspec.lock
dart format --output=none --set-exit-if-changed lib/src/{workspace,workspace_views,editor_viewport,syntax_editing}.dart test/{single_file,android_picker}{,_test}.dart
dart analyze --fatal-infos test/android_picker{,_test}.dart test/single_file{,_test}.dart lib
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/android_picker_test.dart
flutter --no-version-check test --no-pub --concurrency=1 -r expanded --test-randomize-ordering-seed=250016
```

核对 SHA-256：

| 输入或输出 | 值 |
| --- | --- |
| Android 37.1 `android.jar` | `d827b4304f0144ad6332f7a236ccf0659f6bd845f5ba739db475d9e822272c85` |
| Android 37.1 `android-stubs-src.jar` | `f02551f36e2fbd665724cb2b782459ba5e05c939b2d7cbb6f95c5310317e5fac` |
| Android 37.1 `data/api-versions.xml` | `edb1e527e271dcfb4995a917d7a7282c99670a75485bd1779c777024d4cddaf5` |
| Flutter arm64-release `flutter.jar` | `c5c0dfb94cab86e14211b1a7724f1c81187750f04aeb8fa235633bb7c34c686c` |
| Flutter `message_codecs.dart` | `4022bcf74cdb377dcba037bc9cf5e77d55d7b34f0b84307cf18c210d8c0edecb` |
| JVM 输出（含末尾换行） | `da9d338bad0e502ebd7dd216f17047c4ef46a53a1ab40be023cff22fb52293c1` |
| UI 副本生成的 `pubspec.lock` | `9af1eba6fad60a1a3b9c205f2d627ca388342b06ae0e107811776892a39dc720` |

本次临时副本格式与分析通过，补丁从固定对象重新应用后 `lib`、`test` 逐文件相同。
新增 72 项通过；全 UI 随机顺序种子 250016，25 个测试文件共 342 项通过（原有 216、前一检查点 54、本次 72）。

**仍未验收**：实际选择器及提供方、真实来源/权限/URI 校验、活动和进程重启后旧回调隔离、
不同插件请求号协调、真实跨端撤销与超时、同尺寸替换、真实输入流、内存峰值、渲染和 APK。
本合同在模拟宿主中复用既有严格读取，再将内存文本重新编码；不代表生产传输应重复分配整份正文。
