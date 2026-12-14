# 单个文本文件只读预览：应用组件候选

**未接入应用启动，也未注册原生宿主。** 这一步将前一版隔离原型中的手势、
通道、出示和取消逻辑移进独立 Dart 库。公开入口只有 `PreviewTextAction`。
原来的 `main.dart` 不导入它，当前 APK 不会因此出现选择按钮。

## 接入边界

```dart
// 后续由可信宿主提供。此处不获取默认消息端，不自动调用选择器。
final active = ValueNotifier<WorkspaceController?>(controller);
final action = PreviewTextAction(owner: active, port: hostMessenger);
// 同一宿主内切换控制器时更新 active.value，不能用项目名称替代。
// 先 active.value = null，再释放旧控制器；移除组件后释放 active。
```

- 只有确定存在可信宿主时才挂到含 Navigator 和 Scaffold 的应用界面。
  UI22 不公开控制器的 disposed 状态，宿主必须同步给出上述生命周期信号。
  空工作区也可接入，无需在示例中额外打开文件。未提供活动控制器时按钮禁用。
- `lib/preview_text_action.dart` 负责动作、前后台和路由。挂载、重建、重新激活不发消息。
  当前前台手势发出一次绑定查询，再按编号读取一次。首查期间失焦、替换消息端、工作区
  A→B→A、草稿修改后撤回、路由被覆盖、解绑或显式取消都会使旧结果失效。
  系统选择过程可能覆盖 Flutter，已发读请求后暂时离开前台不等同于解绑。
  结果先到时最多等待 5 秒恢复前台，出示前最多等 3 秒复核同一绑定。读轮次为 125 秒，
  取消确认最多等 3 秒。这些是 Flutter 事件循环超时，不是系统杀进程保证。
- `lib/src/selected_text_channel.dart` 是私有部件，兼容既有
  `top.wkbin.tianxuan.review/selectedText.v1`。只有
  `selectedText.binding.v1`、`selectedText.read.v1` 和 `selectedText.cancel.v1`。
  沿用 StandardMethodCodec、版本 1、大端非零 32 位绑定号和 16 位请求号。
  同一消息端在本 isolate 内保留最高已见绑定，拒绝回退、重号和编号耗尽后的复用。
  只接受规范长度、完整结束、编号一致的成功字节串；状态 0 的正文最多 4 MiB，
  严格 UTF-8，拒绝 NUL，保留前导 BOM 和换行。状态 1 取消，2–6 分别为范围、
  长度上限、非文本、长度改变和读取失败；均不带正文。合法终态不再补发取消。
  错误只显示固定文案。取消确认不恢复任何本地轮次。
- `lib/src/selected_text_view.dart` 只收到不可变字符串，不保存 URI、文件名、写入端、
  消息端或工作区控制器。保留选区、用户主动复制、全选和区分大小写的字面查找。
  正文同时受只读字段、只读控制器和仅复制/全选菜单保护。Ctrl/Cmd+S 无保存路径。
  查找上限 256 个 UTF-16 单元，超限提示缩短，不截断用户输入。视图不注入 IDE 的
  可写标签，不更改已有编辑稿，也不声明已获得项目或系统权限。
- `test/preview_text_action_test.dart` 用独立合成帧生成器、内存工作区和模拟消息端。
  复制用例截获平台剪贴板请求，不访问真实剪贴板。未调用应用 main、文件型测试、
  系统选择器、Java 子进程、真实文件提供方、设备或外网。无新增包和 Java 代码。

## 与前版的差异和验证范围

前版原型 `review_entry.dart`（Git blob `69faa5235a5694c617b91ecf521001f596517e99`）
依赖测试部件、临时补丁和新的只读 WorkspaceDocument。本版不导入测试实现，不给
UI22 打补丁，不使用内部 src API，也没有模拟 Android 授权事实。通过原有公开控制器观察
当前草稿，在独立路由阅读单个内存快照。保留 UI22 的目录和编辑器过期保护；
此处不宣称具有完整 IDE 的高亮、草稿比较、目录、行跳转或全量搜索能力。

发现后固定的回归包括：合法失败终态不多发一条取消；`aaaaa` 中反向查找 `aa`
与正向使用相同的非重叠范围；旧“关闭查找”回调既不能关闭正文也不能关闭下一轮查找。
合成帧还覆盖 245、246、65527、65528、4194304 和 4194305 字节、非零缓冲区偏移、
失效后迟到及未知状态。4 MiB 用例只验证解码后进入绑定复核，不代表渲染性能或内存验收。

**结果：** 4 个文件格式一致，5 个目标静态分析无问题；下列 56 项分别顺序、乱序通过。
只核验了 Dart 应用组件和受控消息，不是 Java 重新联调或真机验收。可信提供方、临时只读
授权、原生侧逐字节限制与关闭、Activity 结果归属、进程重启和长文本实际表现仍待后续验证。

## 复跑

从含以下 Git 对象的仓库执行 Bash。0.1.8+9 的应用树和 UI22 分属不同提交，
分别导出指定的 10 个应用文件和 88 个 UI 文件。不要把 UI22 的提交当作完整应用。
使用预置 Flutter 3.50.3、Dart 3.14.3 和锁定依赖的离线缓存；在隔离外网的环境运行。
默认四个候选文件在当前目录的 `tablet_app/` 下，也可将 `CANDIDATE` 设为包含
该目录的绝对路径。测试仅限指定文件，不执行其他存在真实临时文件操作的测试。

```bash
set -euo pipefail
umask 077
export GIT_NO_LAZY_FETCH=1 GIT_OPTIONAL_LOCKS=0
base=01c9836255dc7016536610d9461b1493531b4196
ui22=00d3b5f0faaaf73971c42de1104d36d18e5070f2
app=$(git rev-parse "$base:tablet_app")
ui=$(git rev-parse "$ui22:flutter/tianxuan_flutter_ui")
test "$app" = 93a6c1402d70adc8f462468a74e917ed6c9613e7
test "$ui" = de42fdba958d20d45a02466f3b730ad1f2ba024d
t=$(mktemp -d)
a="$t/tablet_app"
u="$t/flutter/tianxuan_flutter_ui"
mkdir -p "$a" "$u"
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
candidate="${CANDIDATE:-$PWD}/tablet_app"
mkdir -p "$a/lib/src"
copy_candidate() {
  local p="$1" blob="$2"
  test ! -e "$a/$p"
  cp "$candidate/$p" "$a/$p"
  test "$(git hash-object "$a/$p")" = "$blob"
}
copy_candidate lib/preview_text_action.dart 384aeafda39cd28731817ecf9dffd0425a512550
copy_candidate lib/src/selected_text_channel.dart 92fb98f68afebfce0541815c1ae8345e497063d4
copy_candidate lib/src/selected_text_view.dart 812c732277bec65e52755199c6544e52590f0b2d
copy_candidate test/preview_text_action_test.dart 78f60c535f2c16d767de0ed3230d5f68b4eb8a57
test "$(git hash-object "$a/lib/main.dart")" = c145e2fd488224248f6c4cb13ec53adb342f7851
test "$(git hash-object "$u/lib/src/workspace_views.dart")" = 21c5395ff9ff15ff8bf13d18369517b53ba827c4
cd "$a"
dart pub get --offline --enforce-lockfile
test "$(sha256sum pubspec.lock | cut -d' ' -f1)" = b6ada1fb650f87e2f91dfea465cba4f29ec8fcec4049fd93645561e66e1cf530
dart format --output=none --set-exit-if-changed lib/preview_text_action.dart \
  lib/src/{selected_text_channel,selected_text_view}.dart test/preview_text_action_test.dart
dart analyze --fatal-infos lib/main.dart lib/preview_text_action.dart \
  lib/src/{selected_text_channel,selected_text_view}.dart test/preview_text_action_test.dart
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/preview_text_action_test.dart
flutter --no-version-check test --no-pub --concurrency=1 -r expanded \
  --test-randomize-ordering-seed=290018 test/preview_text_action_test.dart
```
