# 单文件只读预览：宿主能力门（Dart，默认关闭）

以 `ac9883508685717e4e490009c24c1fcad10776c1`（0.1.10+11）为对照。仅改可选组件、
其通道和测试，增加 `lib/src/selected_text_gate.dart`。没有修改应用入口、现有只读页、
Flutter UI、Android、清单、依赖或锁文件。**没有原生宿主接线，不是文件权限证明或真机回执。**

## 调用方必须保证的边界

1. `PreviewTextAction(owner: ..., port: ...)` 省略 `gate` 时禁用；传新建的
   `PreviewTextGate(owner)` 也默认禁用。每个活动宿主只保留一个门和一个入口。
   禁用态无触控或无障碍点击动作。挂载、切换焦点、核验空闲门都不发选择器消息。
   这不代表应用其他功能（如启动时创建临时示例）没有 I/O。
2. 必须由可信宿主使用**已有的进程内事实**调用 `begin(port)`，按返回的单次凭证
   调用 `complete`。锁定信号对象、当前控制器对象和消息端对象，不用项目名替代身份。
   `applicationVerified`、`chooserApproved`、`providerApproved`、`pluginRegistered`、
   `activityAttached` 全部明确为真，且 `attachment` 为可信挂接代号（1 至 0xffffffff）
   才能允许前台用户发起手势。未知或否定消耗该凭证；旧凭证、异门凭证不能覆盖当前轮。
   不能通过主动发 binding、任意配置字符串或 URI 返回值取得上述核验结论。
3. 这些布尔量是入口条件，**不是安全沙箱**。Dart 不校验签名、不查询选择器、
   不验证实际返回的提供方或 URI。可信的预先核准策略不能替代原生每次核实实际组件、
   提供方和临时只读授权来源。现有隔离 Java 候选没有提供独立的事前核验链；
   参照 `ops/tablet_picker_integration/README.zh-CN.md`，缺事实时不得挂接启用。
4. 用户主动点击才发首次 binding。代号与事前核验不符时**不发 read**。
   成功路径为同端 binding → 一次 read → 出示前再核 binding；不重读。只把明确的
   `pluginRegistered: false` 或 `MissingPluginException` 标为未注册；
   仅收到空响应标为通道需重验。未启用、核验中、未核验、未挂接、已切换分别显示。
5. 换工作区先清空信号再释放控制器。暂停入口用 `disable()`；解绑、换原生宿主前主动
   `detach()`，即使正在重验、已禁用或组件未挂载。最后 `dispose()` 释放监听。
   重验或失效会丢弃旧手势、结果和展示；有在途 read 时仅向旧端发一次对应取消，
   并不证明原生已停止。旧端未发 read 则不取消。新端不会因这次变更而被探测。
   同一 isolate 内按 messenger 记录最高代号和请求序号；原生解绑后不能复用该代号。
   这不保证跨进程、跨 isolate 或不同 messenger 的原生结果归属。

## 离线复验

基线中取 `tablet_app` 的 lib、test、analysis_options.yaml、pubspec.yaml、pubspec.lock
（17 个跟踪文件）及 `flutter/tianxuan_flutter_ui` 全树（92 个文件）。在独立副本叠加
本次四个 Dart 文件，保留相对路径。用已缓存的 Flutter 3.50.3 / Dart 3.14.3；
`tablet_app/pubspec.lock` SHA-256 为
`b6ada1fb650f87e2f91dfea465cba4f29ec8fcec4049fd93645561e66e1cf530`。

```bash
cd tablet_app
dart pub get --offline --enforce-lockfile
files=(lib/preview_text_action.dart lib/src/selected_text_{channel,gate}.dart test/preview_text_action_test.dart)
dart format --output=none --set-exit-if-changed "${files[@]}"
dart analyze --fatal-infos lib/main.dart "${files[@]}"
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/preview_text_action_test.dart
flutter --no-version-check test --no-pub --concurrency=1 -r expanded \
  --test-randomize-ordering-seed=310010 test/preview_text_action_test.dart
```

隔离网络、合成消息端与内存数据。4 文件格式无变化，5 目标分析无问题。
顺序和种子 310010 各 71/71；逐名保留原 56 项，新增 15 项。两项新增回归先复现：
禁用或重验期间收到解绑，一度能重新接受旧代 73。修复后保留上次认可消息端的弱引用与
代号直至解绑，拒绝旧代，须重新核验新代 74；两个场景均无选择器消息。
未执行全应用测试、AOT、Android 选择、安装或真实文件读取。
