# 0.1.8 应用侧单文件只读入口：隔离验证

**未接入 APK。** 只向临时副本中的应用展示层注入动作。测试使用内存工作区、
被全部截获的 Flutter 消息、合成结果和生命周期事件，不调用应用 `main()`、FFI、
`FixtureWorkspace.create()`、系统选择器、文件提供方或 Java 子进程。未注册生产通道、
新增包、请求权限或访问设备。此前的[双端往返](../android_picker_loopback_review/README.zh-CN.md)
验证了 Dart 与 JVM 实帧；本轮验证应用入口和前后台行为，不能替代真实 Activity 验收。

## 输入和变更位置

| 对象 | 本轮使用 |
| --- | --- |
| 0.1.8+9 `01c9836` | `tablet_app` 中 10 个 Git blob，含原生桥的 Dart 声明、应用展示层、原有测试及锁文件。只编译并注入展示层，不执行原有文件型测试。 |
| 同版 UI21 `cdd776d` | 86 个 blob，UI 树 `12602f5a9e57dfd059c52f9129cf9eec79a5909b`，验证补丁可重放。 |
| 独立 UI22 `00d3b5f` | 88 个 blob，UI 树 `de42fdba958d20d45a02466f3b730ad1f2ba024d`，用于动态测试。0.1.8 原应用没有因此升级。 |
| 只读协议 `9bd4baf` | 从三个历史审阅目录逐项核对五个输入：`single_file.dart`、`android_picker.dart`、`rebase-016.patch`、`attach-review.patch`、`channel_picker.dart`。不复用 0.1.6 的旧按钮布局。 |

- `app-preview.patch`：将 `tablet_app/lib/main.dart` 的原有展示层提取为 `PreviewSurface`。
  启动流程仍没有选择动作；只有测试传入构造器时，才把当前控制器交给动作。
  按钮在底栏左侧，宽度不足 660 逻辑像素时改成带说明的图标。示例计数仍在独立横向滚动区；
  开启动作时注明“仅示例可保存”。另两个补丁段只在测试包中复用已有协议和只读查看器。
- `readonly-view.patch`：只收紧编辑区保存入口和文本菜单，保留复制、全选、搜索与选区。
  保留现有编辑器激活对象、目录快照和过期事件保护。应用该补丁前后，
  UI21 和 UI22 的 `workspace_views.dart` 两版差分完全相同
  （`diff -u` 去前两行后 SHA-256 均为
  `539a552688f8fe17abeef4717055fe5af0458039e399fb60983e809a902f0641`）。
  控制器与高亮的只读约束沿用之前 `rebase-016.patch` 的两个指定段。
- `review_entry.dart`：只作审阅包的 Dart 部件。使用当前消息端和工作区实例，
  既不查找默认平台通道，也不从当前项目推导文件来源。
- `preview_picker_test.dart`：内存替身只记录调用与编辑状态，手动交付绑定、读取、取消回复。
  输入正文只含合成字节。示例计数由测试传入，不作为真实文件读取或授权成功证据。

## 手势、前后台和过期边界

1. 挂载、重建、恢复前台均不自动选择。只在前台且路由当前时响应用户操作。
   每次有效动作最多发一次读取。正常成功次序是 `binding → read → binding`；
   两次绑定查询都不打开文件。第二次点击只取消当前动作。
   这里只模拟 Flutter 手势；没有删除前一版 Android 候选中的系统侧确认。
2. 等待首个绑定回复时丢失前台就作废。已经发出读请求后，系统选择器本身可能使 Flutter
   进入 inactive、hidden、paused，不能仅据此假定活动已销毁。
   如果结果先返回，只留经严格检查的内存快照；最多等待 5 秒的本地计时器。
   恢复前台后再复核同一绑定，复核限 3 秒。复核期间再次失焦就作废。
   这是 Flutter 事件循环中的超时，不是操作系统休眠或进程终止的保证。
3. 显式取消、草稿变化再撤销、切换标签后返回、控制器或消息端替换、上层路由覆盖和
   detached 都会使旧动作失效。只有尚未完成的读请求才需要按原编号取消。
   解绑后只移除本动作持有的查看路由，不弹掉更新的路由。
4. 首版原型暴露了一个可复现的回退问题：原绑定为 73，出示复核已见 74，
   下次却收到旧 73，原型仍发第 5 条消息（读）。现在有效复核见到更高编号就更新该消息端
   的最低可接受编号；旧 73 止于第 4 条（绑定），新 74 从请求 1 开始。
   已取消轮次的迟到高编号不能污染当前轮次。这些数字仅防串轮，不代表授权。
5. 只读快照使用独立路由和控制器。触控保存、Ctrl/Cmd+S、程序化改正文和保存均被拦截。
   历史编辑稿、选区及示例计数保持不变。无 URI、路径、文件名或异常消息进入状态栏。
   单文件结果不能更新项目权限、运行能力或存储登记。

## 复跑

在含固定 Git 对象的仓库根目录使用 Bash，临时目录在工作树外。
使用预置 Flutter 3.50.3、Dart 3.14.3、完整离线工具缓存和应用锁。
测试在隔离外网、仅本机回环的环境运行。只运行列出的测试文件；
`tablet_app/test` 里的其他测试会操作临时文件，不纳入此处验证。

```bash
set -euo pipefail
umask 077
export GIT_NO_LAZY_FETCH=1 GIT_OPTIONAL_LOCKS=0
base=01c9836255dc7016536610d9461b1493531b4196
ui22=00d3b5f0faaaf73971c42de1104d36d18e5070f2
wire=9bd4baf8c4b4338d79d16ab0149485233466453a
app=$(git rev-parse "$base:tablet_app")
ui=$(git rev-parse "$ui22:flutter/tianxuan_flutter_ui")
test "$app" = 93a6c1402d70adc8f462468a74e917ed6c9613e7
test "$ui" = de42fdba958d20d45a02466f3b730ad1f2ba024d
r="$PWD/ops/tablet_picker_entry_review"
t=$(mktemp -d)
a="$t/tablet_app"
u="$t/flutter/tianxuan_flutter_ui"
mkdir -p "$a" "$u" "$t/support"
export_tree() {
  local tree="$1" target="$2" count="$3"
  shift 3
  test "$(git ls-tree -r "$tree" -- "$@" | wc -l)" = "$count"
  git ls-tree -r "$tree" -- "$@" | while read -r mode kind hash path; do
    test "$kind" = blob
    mkdir -p "$target/$(dirname "$path")"
    git cat-file blob "$hash" > "$target/$path"
    test "$(git hash-object "$target/$path")" = "$hash"
  done
}
export_tree "$app" "$a" 10 lib test pubspec.yaml pubspec.lock analysis_options.yaml
export_tree "$ui" "$u" 88
for src in single_file_review/single_file.dart \
  android_single_review/{android_picker.dart,rebase-016.patch} \
  android_picker_loopback_review/{attach-review.patch,channel_picker.dart}; do
  out="$t/support/$(basename "$src")"
  git show "$wire:ops/$src" > "$out"
  test "$(git hash-object "$out")" = "$(git rev-parse "$wire:ops/$src")"
done
cd "$t"
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then exit 1; fi
apply() {
  git apply --check --whitespace=error "$@"
  git apply --whitespace=error "$@"
}
cd "$u"
apply --include=lib/src/workspace.dart --include=lib/src/syntax_editing.dart "$t/support/rebase-016.patch"
apply "$r/readonly-view.patch"
cd "$a"
cp "$t/support/"*.dart test/
apply --include=test/single_file.dart "$t/support/rebase-016.patch"
apply "$t/support/attach-review.patch"
apply "$r/app-preview.patch"
cp "$r"/{review_entry.dart,preview_picker_test.dart} test/
test "$(git hash-object lib/main.dart)" = f3f9363740968e1f4852b8dd51feb8f01c0d03d3
test "$(git hash-object "$u/lib/src/workspace_views.dart")" = e3efadd754311be6cbf1fc01d3968e9cc925ecc9
test "$(git hash-object test/channel_picker.dart)" = 8f33ca1c74bcb0f00855a4bd5971f580ca92afbf
dart pub get --offline --enforce-lockfile
test "$(sha256sum pubspec.lock | cut -d' ' -f1)" = b6ada1fb650f87e2f91dfea465cba4f29ec8fcec4049fd93645561e66e1cf530
dart format --output=none --set-exit-if-changed lib/main.dart \
  test/{single_file,android_picker,channel_picker,review_entry,preview_picker_test}.dart \
  ../flutter/tianxuan_flutter_ui/lib/src/{workspace,workspace_views,editor_viewport,syntax_editing}.dart
dart analyze --fatal-infos lib/main.dart test/review_entry.dart test/preview_picker_test.dart
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/preview_picker_test.dart
flutter --no-version-check test --no-pub --concurrency=1 -r expanded \
  --test-randomize-ordering-seed=280018 test/preview_picker_test.dart
```

本轮：10 个文件格式检查通过；上述三个目标静态分析无问题。
UI22 组合下 **20 项各通过两次**（顺序、种子 280018），不是 40 个不同测试。
用例覆盖 1024×720、420×360 和 480×220 三个合成视口。未执行完整 UI 套件。

## 最小候选接线清单（本轮未做）

1. 保持原有应用启动和示例观察者。确认可信宿主已就绪后，才在
   `tablet_app/lib/main.dart` 提供单一入口；没有可信宿主时不显示动作。
2. 单独提取只读轮次、内存快照和查看器，提取严格封包、调用端及当前绑定复核。
   本原型通过测试部件访问内部状态，正式模块应改为受限的“已发读请求 / 复核绑定”接口，
   不暴露可写轮次、模拟活动或测试消息端。
3. 对目标 UI 版本复核 `workspace.dart`、`syntax_editing.dart`、`workspace_views.dart`、
   `editor_viewport.dart` 的窄改动。保留原有工具栏、目录快照、标签和草稿保护。
4. 原生插件注册、可信本地提供方核准、Activity 绑定与回调、进程重启、挂起超时、
   真实临时 URI 权限及真机文件读取仍须独立验收。本次没有新增任何 Java 产品依赖。
