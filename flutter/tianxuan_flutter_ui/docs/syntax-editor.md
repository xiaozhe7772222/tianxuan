# UI-17：明亮编辑器着色与输入保护

本次把 [UI-16 词法计算](syntax.md) 接入 Flutter 工作区编辑器。测试只用内存文件与合成草稿，不调用真实工作区、宿主后端、模型或网络。没有变更 `WorkspaceFiles`、`WorkspaceDocument`、保存许可、词表、原始配色或 4 MiB UTF-8 限额。这里不证明 APK 已集成、ARM64 平板帧率或某种输入法的实机行为。

## 从原件到编辑器

参考 v0.46.0 的 `feature/workspace/src/main/java/top/wkbin/tianxuan/ui/workspace/CodeEditorScreen.kt`（Git blob `699864531eac86830fa05492861248c46970945c`）和 `feature/components/src/main/java/top/wkbin/tianxuan/ui/components/SyntaxHighlighter.kt`（Git blob `2aa70dfed8490c561b030035d2b138464c93962c`）。`lib/src/syntax_lexer.dart` 与 UI-16 逐字节相同。

| 原字段或逻辑 | 本次实现和差异 |
| --- | --- |
| `relativePath`、`extension`，第 133–137 行 | 只取文件名最后一个点之后的后缀，忽略父目录中的点。保留 `.env` 这类点文件的后缀；无后缀走通用扫描。背景任务只捕获不可变正文和后缀，不接收工作区对象或完整路径。 |
| `editorState`、`contentRevision`、`snapshotFlow`，第 139–154 行 | `EditorBuffer.text` 仍为此缓冲区从创建到关闭的同一个 `TextEditingController`，内部派生类只重写样式构建。着色通过独立的状态通知刷新视口，不向编辑值回写文本、选区或组合范围，不触发保存。 |
| `isInitialHighlight`、`collectLatest`、`delay(500)`、`Dispatchers.Default`，第 155–171 行 | 首次跟随活动缓冲区时，若稿件非空、未组合且未超限，立即请求后台计算；空稿首次输入非空正文也适用；后续编辑最后一次停顿 500 毫秒才发起。纯选区变更不触发计算，也不重置计时器。使用原生 Dart `Isolate.run`，不是在逐键或绘制回调内扫描。切回之前的标签时重新建立该活动稿的首轮计算。 |
| `highlightedRanges`、`OutputTransformation`，第 243–260 行 | 在绘制前要求请求序号、当前控制器身份、当前正文一致，且未销毁、未组合。只检查区间长度不能挡住等长错稿，因此旧稿从 A 变到 B 再变回 A 也必须丢弃旧结果。新草稿到来即撤下不匹配的旧颜色。 |
| `SyntaxPalette` 与 `SpanStyle` | 原调用未显式选择配色；此浅色界面明确使用原件明亮色板。整稿默认色由父 `TextSpan` 继承，覆盖区间按顺序插入并补齐原字符串空隙。关键词字重 700、JSON 键 500、注释斜体；其余未指定属性继承。字号变化重用子段，正文与换行不重组。 |

同一工作台最多一项扫描在途和一份待处理快照。新稿取消计时和排队稿，撤销旧请求序号；已经运行的 isolate 可以自然结束，但旧成功和旧失败都不能覆盖新结果。切换项目、切换标签、关闭缓冲区、销毁工作台均使旧请求失效。不会对同一工作台的每次编辑并行创建扫描任务。

正在组合时，无论旧解析是否完成，编辑器均使用 `super.buildTextSpan`，由 Flutter 处理组合下划线。提交后重新按防抖处理。不会把失焦、颜色结果或弹出菜单当作确认输入的指令。

## 只读状态和资源边界

在“编辑器选项”末尾查看当前状态。该行不执行操作，没有读写权限含义。

| 状态 | 判定和效果 |
| --- | --- |
| 纯文本：无着色区间 | 空稿不启动任务；非空但没有覆盖区间时也只用默认色。 |
| 语法着色：处理中 | 正在等待防抖、排队或后台计算。继续显示现在的原文，不沿用旧稿的颜色。 |
| 语法着色：明亮 | 验证通过的当前稿；已构建并复用不可变子段。 |
| 纯文本：正在组合输入 | 组合范围有效且非空，暂停着色，仍绘制原生组合标记。 |
| 纯文本：超过着色长度 | 超过 512,000 个 UTF-16 单元，不启动扫描。恰好达到界限仍允许计算。 |
| 纯文本：着色区间过多 | 除全稿默认色外，最多投影 1,024 个覆盖区间，含间隙最多 2,049 个子段。1,025 个起整稿退回纯文本，不截断或局部着色。原生后台扫描仍按原词法规则计算，过密时不把整个区间表传回 UI。 |
| 纯文本：着色暂不可用 | 后台异常、返回了错误正文或错误配色时回到默认色，不向用户显示异常中的原文。下一次有效编辑仍可重试。 |

1,024 是本次新增的**显示预算**，不是旧版扫描器上限，也不是根据真机帧率推导的性能承诺。超限不会把文档改成只读，也不会绕过独立的保存校验。

## 离线复验

使用已缓存依赖的 Flutter 3.50.3、Dart 3.14.3，linux_x64。在 UI-16 的独立副本中只加入 `test/syntax_editor_test.dart`，再与本提交用**同一文件**执行前两条命令。文件 SHA-256：`d62052689f58831a082bdd991193c80f2c94ab7f6331e3fdb2ef63632d8027d7`。

```sh
dart pub get --offline
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/syntax_editor_test.dart
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/syntax_editor_test.dart test/syntax_projection_test.dart test/syntax_session_test.dart
dart format --output=none --set-exit-if-changed lib test tool
dart analyze --fatal-infos lib test tool
flutter --no-version-check test --no-pub --concurrency=1 -r expanded
```

- UI-16 仅有词法计算，无可见着色或降级提示，6 项均因未观察到期望样式或提示失败（退出码 1）。本次同文件 6 项通过（退出码 0）。检查 `RenderEditable.text` 实际排版输入，不只检查解析器返回值；覆盖代码、JSON、Markdown、反向选区、CRLF、表情、显式保存、组合输入、换行、字号、查找标记、过密降级与恢复。模拟输入连接日志中，重着色不产生 `setClient`、`clearClient`、`setEditingState`。
- 另 3 项覆盖只传文件后缀、真实云端 Dart isolate、320×96dp 可用空间与 1.6 倍文字下可滚动查看只读状态。后台用 512,000 单元的 256,000 个覆盖区间、同长度全 LF 和稀疏着色稿分别核验过密、无标记、允许着色；不将后台计算等同于把整份大稿排版在屏幕上。
- 另 11 项使用可控时钟和延迟结果，精确检查 499/500 毫秒、连续 10 次编辑、排队替换、等长改稿与 A→B→A、同路径重建、组合输入、关闭与销毁、512,000/512,001、4 MiB、1,024/1,025、异常与恢复。20 项组合全部通过。
- 已有编辑、输入、短窗、搜索、跳转及保存回归单独组合 64 项通过；未更改这些旧用例。上述 20 项和 64 项均已包含在 216 项全量套件中，不能重复累加为独立覆盖。

## UI-25：同一编辑器在两次挂载间移交着色

宿主可以复用同一个工作区控制器，但替换 IDE 的组件键，或在 IDE 外面加一层宿主组件。新工作台会先订阅当前编辑器，旧工作台稍后才销毁。这不等于切换到另一份同名文件，也不是对某个 APK 已触发该路径的断言。

- 原来的请求票号只在单个 `SyntaxSession` 内比较。旧会话被销毁时会把共享编辑器切回纯文本，新面板收到通知后在组件树锁定期间请求重建。即使没有销毁，旧会话迟到的着色结果也可能覆盖新状态。
- 每个语法编辑控制器同一时刻只保留一位着色所有者。交接时先撤销前任的请求、监听、计时器和排队稿，不清空继任者的投影。完成后台计算后额外校验所有权。已运行的任务仍可自然结束，不强行终止 isolate；卸下最后一位所有者时仍回到纯文本。
- 不捕获或屏蔽框架异常，不修改文本、选区、组合范围、文件名、词表、颜色、延迟、保存端口或宿主页面。这里只处理一个工作区在挂载间交接，不提供多个独立编辑器同时编辑同一缓冲区的协同协议。

第一类结果是 Flutter 组件测试里的调试断言，不据此断言发布包会崩溃。第二类用可控后台任务注入不同的完成结果，以验证移交时的隔离；并非说相同正文经默认词法器会产生不同结果。

### 离线复测

在 UI-23（`22dfcd6bb2d1f159f1e3747ba467ac64cf0eb458`）和 UI-24（`52cb658e48d905f0c3bcb047f37f35d4e11cd8ed`）的独立副本中分别只加 `test/syntax_remount_test.dart`，文件 SHA-256 为 `bc0fa74b123346b35bb3e8b3f793f0bdb718dde4ef1d28c964e3a617052c7fb7`。第一条在旧、新包分别执行，第二条仅在新包执行。

```sh
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/syntax_remount_test.dart
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/syntax_remount_test.dart test/syntax_handoff_test.dart test/syntax_session_test.dart test/syntax_editor_test.dart
```

同一文件在 UI-23 与 UI-24 均为 0/4（各退出码 1）。前两项给同一份草稿新增宿主包装或更换组件键，均触发 `_EditorViewport` 的 `setState() or markNeedsBuild() called when widget tree was locked`。后两项中旧会话销毁、迟到的空结果分别将新状态从 `colored` 覆盖为 `plain` 和 `dense`。UI-25 为 4/4（退出码 0），草稿、选区和原编辑控制器不变，未增加读取或写入。

再加入 6 项计时、排队、旧成功或失败、组合输入与清理交接测试，连同原有 17 项编辑器及会话测试，专项共 27 项通过。仅是离线 Flutter 组件和可控任务复测，不代替整包回归、APK 安装或平板验证。
