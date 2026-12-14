# 单文件只读旁路：Flutter ↔ JVM 实帧联验

**这不是 Android 真机验证，也没有注册生产入口。** 在隔离的 0.1.6 工作台副本上点击按钮，
使用 Flutter 测试消息端、两端官方 `StandardMethodCodec`、匿名管道和
[原 Java 通道](../android_picker_channel_review/SelectionChannel.java)。
JVM 活动、确认手势、回调和输入流均为测试替身；没有 Android 框架、选择器、真实文件或设备权限参与。

## 边界

- `channel_picker.dart`：独立、可注入 `BinaryMessenger` 的 Dart 调用端。创建时不发消息。
  `attach-review.patch` 仅在测试副本追加 `part`，复用
  [已有协议](../android_single_review/android_picker.dart) 的七字节身份、严格读取解包及内存输入。
  不把模拟的 Activity 回调当作 Java 端响应。Dart 调用端本身没有进程、文件或网络接口。
- `channel_picker_test.dart`：测试端只允许固定通道名，所有请求由测试消息端截获，不转发给实际平台。
  唯一子进程是固定的 `/usr/bin/java`、固定参数、固定临时编译目录及固定入口类。
  `runInShell:false`、`includeParentEnvironment:false`，无可选命令、外部参数或模型输入。
  子进程使用 128 MiB 堆上限，30 秒兜底停止，单次管道等待 5 秒，关闭和进程退出各限 3 秒。
  只在独占的新临时目录中运行，勿在已含类文件或替换过依赖的目录中运行。
- `PickerLoopback.java`：JVM 对端只有一个固定脚本。先用官方 codec 独立生成期望请求并逐字节比较，
  再把 **Dart 实际发出的原字节** 交给未修改的 `SelectionChannel`，不重新构造响应。
  Flutter 端收到原始回复字节视图，特意加非零缓冲区偏移；输入、输出与末端 EOF 都有界。
  只执行该单一测试脚本，不从管道接受方法选择、命令、路径、URI 或正文。

## 请求与撤销

通道名 `top.wkbin.tianxuan.review/selectedText.v1`。每次动作先取当前绑定号，活动成立才发读请求。
绑定回复只接收规范成功信封中的 5 字节（版本 1、非零 u32 大端）；
读和取消均携带同一前缀与非零 u16 大端请求号。取消回复仅接受无尾随数据的布尔成功信封。
空平台回复、非法长度、其他类型、平台错误或错误轮次都不是空文件。

同一 isolate 中相同消息端一次只能有一个调用者、一个未结动作。
同一绑定上的请求号从 1 递增至 65,535，达到上限不回绕；释放调用者后仍保留高水位。
仅更高的绑定号重新从 1 开始。不同消息端、隔离区或进程之间没有此保证。
这些编号不证明用户身份、文件来源或权限。Java 端独立的 Android 活动请求号也不是这个 u16。

等待绑定时取消不发读取或无目标的取消；已发送读取时，仅对其原编号发取消。
本地立即失效，不等待原生回执；未命中、不可解码或 3 秒无回执都不能使旧正文复活。
Dart 整轮上限 125 秒，区别于 Java 自身的 120 秒。
这不保证系统选择器关闭、第三方阻塞可强制终止、消息端能撤回已发送的回调或系统临时授权立即撤销。

## 可检查的往返

| 管道序号 | 实际检查 |
| --- | --- |
| 1–3 | 绑定 1 / 请求 1：按钮触发，Java 后台读取、关闭后暂扣主线程回调；再次点击，回复取消，ACK 为真。 |
| 4–5 | 同绑定 / 请求 2：重放旧主线程回调和旧活动结果，旧流打开 0 次。新正文保留 BOM、汉字、补充字符和 CRLF；单独只读路由关闭后原草稿、选区和脏标志不变，原工作区写入 0 次。 |
| 6–8 | 请求 3：Java 已送出正文，Dart 故意暂扣；此时取消 ACK 为假。下一请求已开始才交还旧帧，不能完成新请求。 |
| 9–20 | 请求 4–9：依次为系统取消、范围拒绝、4 MiB+1、非法 UTF-8、长度变化和关闭失败。非成功回复无正文。 |
| 21–24 | 请求 10、11：正好 4 MiB 逐字节核对；后台在上限后只再请求 1 字节。活动解绑使另一个未结动作收到取消。 |
| 25–28 | 绑定 2：旧活动结果无效；请求 1 成功空文件，重建 Dart 调用者后请求 2 仍能完成。双方退出前无未结回调。 |

共 13 次绑定、13 次读取、2 次取消，28 个请求正文合计 807 字节。测试传输只增添
一字节请求长度；回复另带一字节测试序号与四字节长度，外加一个空同步标记。
JVM 标准输出固定 4,194,732 字节（含测试头），标准错误为零、退出码 0。
正式方法不含测试序号、标记或日志。单条请求上限 64 字节，单条回复上限 4 MiB + 15 字节。
全部正文为内存合成值，通道不另附 URI、名称、路径、提供方或异常信息，正文自身不做字符串替换。
另有纯 Dart 拒绝测试：上下文切换、并发、失效、编号穷尽、畸形帧、错轮、无回执、超时和草稿 ABA。
穷尽的是 Dart 请求编号；不是启动 65,535 次 Android 选择器。

## 从固定对象离线复跑

要求 Bash / Linux、`/usr/bin/java` JDK 21、预置 Flutter 3.50.3 / Dart 3.14.3 与离线 pub 缓存。
Flutter 自己的 `packages/flutter_tools` 也必须提前按其锁文件完成离线解析；`--no-pub` 仅跳过项目解析，
无效的 SDK 工具包配置仍会触发缓存更新。
`FLUTTER_ROOT` 和 `JAVA_HOME`（Temurin 21）需为绝对路径。执行前隔离外网，仅 Flutter 本身的本机测试服务需要回环；
管道不使用套接字。无需 Android SDK、系统授权或其他包。需有以下固定 Git 对象；
脚本禁用按需联网。由含本目录的仓库根开始，临时目录在工作树外。
`-source 17 -target 17` 是 Java 源码及 class 等级，不等同于证明所有 Android API 可用。

```bash
set -euo pipefail
export GIT_NO_LAZY_FETCH=1 GIT_OPTIONAL_LOCKS=0
base=a99442fafe6ebd22ba3c7df84490cd64cc01891f
pin=b1d941a102a21ca8d141ef2a291efc22a0005ac7
tree=$(git rev-parse "$base:flutter/tianxuan_flutter_ui")
test "$tree" = 63b426839d1f91108dd00d294c9dacc7bd3f1527
test "$(git rev-parse "$base:tablet_app/pubspec.lock")" = 93e24f86a00d71b90b8be31bb068c48d54d55903
r="$PWD/ops/android_picker_loopback_review"
t=$(mktemp -d)
ui="$t/ui"
mkdir -p "$ui" "$t/old" "$t/contract" "$t/channel"
git archive "$tree" | tar -x -C "$ui"
test "$(git ls-tree -r "$tree" | wc -l)" = 78
git ls-tree -r "$tree" | while read -r mode kind hash path; do
  test "$kind" = blob
  test "$(git hash-object "$ui/$path")" = "$hash"
done
extract() {
  git show "$pin:ops/$1/$2" > "$t/$3/$2"
  test "$(git hash-object "$t/$3/$2")" = "$(git rev-parse "$pin:ops/$1/$2")"
}
for f in readonly-ui.patch single_file.dart single_file_test.dart; do
  extract single_file_review "$f" old
done
for f in rebase-016.patch android_picker.dart android_picker_test.dart; do
  extract android_single_review "$f" contract
done
extract android_picker_channel_review SelectionChannel.java channel
test "$(git hash-object "$t/channel/SelectionChannel.java")" = a9069cdf3a898591caa854d76a48926dd8cf8f7a
cd "$ui"
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then exit 1; fi
cp "$t"/old/single_file{,_test}.dart test/
git apply --check --whitespace=error --exclude=lib/src/workspace.dart "$t/old/readonly-ui.patch"
git apply --exclude=lib/src/workspace.dart "$t/old/readonly-ui.patch"
git apply --check --whitespace=error "$t/contract/rebase-016.patch"
git apply "$t/contract/rebase-016.patch"
cp "$t"/contract/android_picker{,_test}.dart test/
git apply --check --whitespace=error "$r/attach-review.patch"
git apply "$r/attach-review.patch"
test "$(git hash-object test/android_picker.dart)" = c33439434c1c41d76708524c02ad1a1a895f85e5
cp "$r"/channel_picker{,_test}.dart test/
f="$FLUTTER_ROOT/bin/cache/artifacts/engine/android-arm64-release/flutter.jar"
test "$(sha256sum "$f" | cut -d' ' -f1)" = c5c0dfb94cab86e14211b1a7724f1c81187750f04aeb8fa235633bb7c34c686c
mkdir -p bridge-jvm/classes "$t/temurin"
ln -s "$f" bridge-jvm/flutter.jar
args=(-proc:none -encoding UTF-8 -Xlint:all,-options -Werror -cp "$f")
sources=("$t/channel/SelectionChannel.java" "$r/PickerLoopback.java")
/usr/bin/java -XX:-UsePerfData -m jdk.compiler/com.sun.tools.javac.Main \
  -source 17 -target 17 "${args[@]}" -d bridge-jvm/classes "${sources[@]}"
"$JAVA_HOME/bin/javac" -J-XX:-UsePerfData --release 17 \
  "${args[@]}" -d "$t/temurin" "${sources[@]}"
diff -qr "$t/temurin" bridge-jvm/classes
test "$(find bridge-jvm/classes -name '*.class' -type f | wc -l)" = 11
dart pub get --offline
test "$(sha256sum pubspec.lock | cut -d' ' -f1)" = 7297de7a38ae38abe14bdfc091c4ada0d0b0e7741aba615c4af4bfebd97f7779
dart format --output=none --set-exit-if-changed test/{single_file,android_picker,channel_picker}{,_test}.dart lib/src/{workspace,workspace_views,editor_viewport,syntax_editing}.dart
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/channel_picker_test.dart
```

## 实际验收与剩余工作

- 首轮离线专项 21/21；在新目录按固定 Git 对象恢复，逐项核对 78 个 UI 与 7 个审阅 blob，
  重放三份补丁，`test/android_picker.dart` 的 Git blob 仍为
  `c33439434c1c41d76708524c02ad1a1a895f85e5`。使用 SDK 格式化两个恢复的 Dart 输入后，
  上列 10 个文件的格式检查无变化。
- 恢复后使用的依赖来源：**仍是指定的 0.1.6 UI 源码**，恢复缓存依据 0.1.8 应用锁，
  其 `tablet_app/pubspec.lock` 与 0.1.6 的 Git blob 完全相同（`93e24f86a00d71b90b8be31bb068c48d54d55903`）。
  25 项托管包与 4 项 SDK 包的版本、来源、描述（含托管包哈希）逐项匹配应用锁；
  此次 UI 解出的 `pubspec.lock` SHA-256 为
  `7297de7a38ae38abe14bdfc091c4ada0d0b0e7741aba615c4af4bfebd97f7779`，
  与首轮 `9af1eba6fad60a1a3b9c205f2d627ca388342b06ae0e107811776892a39dc720` 不同。
  未将两个环境视为完全相同，未改写应用锁。
- 恢复后独立编译：OpenJDK 21.0.13.1 的 `-source 17 -target 17` 与 Temurin 21.0.13.1 的
  `--release 17` 各生成 11 个 class（major 61），逐文件一致。此次 `SelectionChannel.class` SHA-256 为
  `f932266248c4f01236ef550260d7f4e743109d39eb08619f81126104d4533ba6`。不提交任何编译产物。
- 恢复后的专项复验：**21/21 通过**，含 1 项跨进程往返和 20 项 Dart / 工作台测试。
  本轮只运行上述文件，不将全 UI 套件或其他目标计为通过。

最小候选接线清单（尚未实施，不可把整个审阅目录加入应用）：

1. Android 宿主：独立评审 `AndroidSelectionPlugin.java`、`SelectionChannel.java` 两份源码；
   在 `tablet_app/android/app/src/main/` 下用独立 `MainActivity.java` 注册插件，
   同步 `AndroidManifest.xml` 的启动类。必须先有单独核准的本地提供方及包身份，未确认则不启用。
   不请求新增存储权限或持久 URI 授权。
2. 应用 Dart：`tablet_app/lib/main.dart` 只注入单一调用端、显式按钮与释放动作。
   新增单文件视图/轮次模块（`single_file.dart` 的 0.1.6 形态）和通道模块
   （`PickWire`、状态、内存输入及 `ChannelPicker`）。不引入模拟活动、`PickerLoopback`、
   测试驱动或 `dart:io` 进程入口。当前 `_accepted` 只是对可信端所承诺的单个快照的投影，
   不是 Dart 自行验证 URI；不能据此更新示例计数、项目权限或运行能力。
3. UI 的 `flutter/tianxuan_flutter_ui/lib/src/`：`workspace.dart` 拒绝写入，
   `syntax_editing.dart` 限制正文变更，`workspace_views.dart` 移除保存按钮和快捷键，
   `editor_viewport.dart` 只读并保留复制/全选；沿用原有搜索。需针对目标 UI 版本重新核对，勿盲套旧补丁。

尚未验证真实 Flutter 引擎与 Android Activity、系统选择器和提供方身份、授权标志、进程重启及
跨引擎旧结果隔离、其他插件请求号冲突、真实输入流中断、同尺寸替换、跨端大文件内存峰值或 APK。
