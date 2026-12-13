# 只读选择结果：系统观察和应用交付分开

**独立 Dart 内存测试，未接入 Android、Flutter 或预览应用。** 输入是枚举和对象身份。
唯一可出示的值是 `Fixture.marker`；没有 URI、文件名、正文、权限请求或平台调用。
“出示”表示测试能从 `present` 取到一次标记，不表示界面或设备通过验收。

## 为什么需要这一层测试

对照 [687ca3ea](https://github.com/xiaozhe7772222/tianxuan/tree/687ca3ea7d2b9d2c4623c7ed0e9dcbb43d2e0ec4)：

- `tablet_app/test/preview_text_action_test.dart:403–419,629–653,1374–1399,1572–1587,1633–1658`
  已测试解绑、旧结果、事前提供方及活动条件。`lib/src/selected_text_channel.dart:29–53,82–118`
  的回包只有版本、代号、请求号、状态与成功正文。Dart 无法从它判断本次结果发送方或系统授权的有效期。
- `ops/android_picker_channel_review/SelectionChannel.java:166–177,193–209`
  按待办、阶段、请求码、宿主存活和结果决定排读及交付；并非发送方身份证据。
  [框架核对](../tablet_picker_framework/README.zh-CN.md)显示，系统可在应用收到回调之前处理授权；
  应用销毁不能证明系统授权已撤销。

## 这份模型要求什么

每个合成手势独占一条轨迹。结果唯一归属、发送方、提供方分别需要明确肯定；
授权分发须有独立证据，表明是本轮新发的临时只读权，不能仅凭返回的读标志。
接收时及读完待展示时还各需一份新的只读观察。这里模拟的是**证据充分时的决策**，
不假定真实系统能提供这些证据。任一来源不明就不能用成功回包替它背书。

- `distribution` 记录分发事实，`last` 记录最近独立观察。
  `observedAfterDestruction` 只接受销毁之后新开窗口的回报；没有回报为 null，
  与实际报告未知、已无权限或仍只读分开。分发、读完、销毁及更新观察窗口都会使旧令牌失效。
- 事前已发现来历不明的访问权，或分发后只读条件不再成立，本轮永久停止。
  后续正面样本可以更新系统记录，不能恢复应用资格。首次停止原因与组件是否销毁分别保留。
- 即使标记已暂存，取消或销毁都会丢弃它。测试仍强行送入迟到事件、旧手势和重复回报，
  验证它们不会生成第二次交付。新实例必须独立核对。

## 复验

在本目录使用原版 Dart SDK 3.14.3，无依赖、无需 pub get：

```bash
dart format --output=none --set-exit-if-changed delivery_trace.dart delivery_trace_test.dart
dart analyze --fatal-infos delivery_trace.dart delivery_trace_test.dart
dart --disable-dart-dev delivery_trace_test.dart
dart --disable-dart-dev --enable-asserts delivery_trace_test.dart
```

两种运行模式逐项检查相同的 47,628 条合成组合：
三个身份条件各 3 种、分发 4 种（含未记录）、前后观察各 7 种（含无回报），
以及无中断或在分发前、结果前、读完前、展示前分别取消或销毁，共 9 种时序。
矩阵内 35 条到达模拟读、21 条暂存、仅 1 条满足全部条件并可交付。
其余均无可交付值。另测跨实例、矛盾历史、过期及重放；计数不包括这些专项用例。
这只是模型要求，不是现有原生代码已经实现的保证。
