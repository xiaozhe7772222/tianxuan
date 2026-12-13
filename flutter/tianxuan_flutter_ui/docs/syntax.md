# UI-16：v0.46.0 词法区间对照

**本文记录 UI-16 的独立纯 Dart 词法计算。** 编辑器接入另见 [UI-17](syntax-editor.md)。在 UI-16 检查点中，未导出公共 API，未改编辑器、宿主或 APK。这里不渲染彩色文本，也不调用输入法；“通过”只指下述扫描、样式和边界对照，不指真机输入、整套编辑器或所有可能文本。

## 原件与调用边界

基线 `xiaozhe7772222/tianxuan@4fd6a503b33ec1888824957bfdbbd71735716024`：

- `feature/components/src/main/java/top/wkbin/tianxuan/ui/components/SyntaxHighlighter.kt` 全部 257 行，Git blob `2aa70dfed8490c561b030035d2b138464c93962c`。本次扫描器只对照这一个对象。
- `feature/workspace/src/main/java/top/wkbin/tianxuan/ui/workspace/SyntaxHighlighter.kt` 是上述对象的别名，Git blob `072e6b32834be37dfdb18241e099ef52d922e72f`。
- 同目录 `CodeEditorScreen.kt`，Git blob `699864531eac86830fa05492861248c46970945c`。原调用第 133–171 行取路径最后一个点后缀，未显式传入调色板；首次非空稿立即计算，后续编辑防抖 500 ms、取消旧收集并在后台计算。第 243–260 行复用 `OutputTransformation` 并检查范围。这些是调用方职责，**不是本提交已实现的功能**。

## 字段与分支

入口 `SyntaxHighlight(text, extension, isDark: true)`。保留同一个输入字符串，不拆行重组，不改换行、Unicode 或光标。`extension` 是后缀本身，转小写后精确匹配，不删点号、不去空白、不补路径。`spans` 依添加顺序给出 `start`、`end`、`argb` 和 `style`，区间为 UTF-16 左闭右开。`style.color` 是调色板字段，`weight`、`italic` 未设置时为 null，不能解释成显式清除宿主格式。

| 原调色板字段 | 深色 ARGB（默认） | 明亮 ARGB | 额外样式 |
| --- | --- | --- | --- |
| default → base | FFDCE6F5 | FF24292F | 无 |
| keyword | FFFF7B72 | FFCF222E | Bold，700 |
| type | FFFFA657 | FF953800 | 普通类型未指定字重；JSON 键复用此颜色，Medium，500 |
| string | FFA5D6FF | FF0A3069 | 无 |
| number | FF79C0FF | FF0550AE | 无 |
| comment | FF8B949E | FF6E7781 | Italic |
| function | FFD2A8FF | FF8250DF | 无 |

| 原件行 | 对应行为 |
| --- | --- |
| 12–61 | 七个颜色字段、两组原始色值；87 个不同关键词和 42 个不同类型。原集合中的 `from`、`boolean` 各有一次重复，按集合去重，大小写敏感。 |
| 67–89、256 | 空稿不产生区间；非空先覆盖整个稿件的默认色，再添加覆盖区间。`text.length > 500 × 1024` 时只保留默认色。恰好 512,000 个 UTF-16 单元仍扫描；与编辑器 4 MiB UTF-8 文件限额不同。 |
| 91–117 | 通用模式识别双斜线；仅 py、sh、bash、zsh、yaml、yml、toml、conf、env 识别井号；仅 sql 识别双连字符。行注释在 LF 前结束，保留 CR。块注释取第一个闭合符，保留原件 `/*/` 的重叠闭合行为，未闭合则直到文末。 |
| 119–137 | 单引号、双引号、反引号。反斜线优先跳过下一个单元，包括 LF；未转义 LF 只允许反引号跨行。 |
| 140–169 | 通用数字以十进制数字开头，后续只额外接受 `.xXbBaAfFL_`，不是完整十六进制。标识符以字母或下划线开头，后续允许数字。优先关键词，再是内置类型或多单元大写开头，最后才是紧贴左括号的调用。 |
| 171–212 | JSON 仅认双引号，跳过 Kotlin 空白后遇冒号为键；数字首字符允许负号，后续额外接受 `.eE+-`。字母串中仅小写 true、false、null 为关键词，不做 JSON 合法性校验。 |
| 214–254 | md、markdown 仅按 LF 分行；判断前去掉行首空白，但区间仍从行首计算。井号、三个反引号、大于号分别标整行关键词、注释、类型。连字符、星号、加号后紧跟普通空格时只标前导空白、标记和该空格。没有围栏跨行状态。 |

非空稿的默认色按需生成。其余区间按 256 个一页存储，每个使用两个 32 位无符号数，读取时才生成带颜色的记录。不保存词的拷贝，不为每一行创建对象，超限不分配区间页。ASCII 分类走直接比较，非 ASCII 分类按 UTF-16 单元缓存，每个 isolate 最多一张 64 KiB 表。

## 差分证据

在临时目录将**未经修改的原件**交给 Kotlin/JVM 2.3.20、OpenJDK 21.0.13.1。Compose 依赖只用记录颜色、字重、斜体、原文和 `addStyle` 调用顺序的值对象替身，不模拟界面、真实排版或平台 API。每份输入都检查原文相等；Dart 侧还核对原字符串对象身份。参考程序、编译产物和二进制流不入包，不要求在项目里安装 JVM。

- 对所有 65,536 个 UTF-16 单元逐个比较字母、数字、大写、空白。直接使用 Dart 3.14.3 的 Unicode 分类有 16 处差异；按参考 JVM 固定这些单元后四项全部一致。`test/syntax_lexer_test.dart` 单列 16 个回归值。此参考不是所有 Android 版本的 Unicode 数据承诺。
- 30 份可读夹具、258 份词表及边界、18 份扩展名、11 个符号长度 0–4 的全部 16,105 种字符串各测 5 个扩展名、每个 UTF-16 单元各测 4 个上下文、2,048 份固定种子组合、9 份临界长度、6 份大稿，共 **345,038 份**。文本均为合成输入。
- 逐份先深后浅，累计 **2,657,170 个区间**。起止、ARGB、字重和斜体逐条对比，差异为 0；Dart 重放与参考流的逐字节比较也通过。30 份可读夹具直接列出每个覆盖区间，另外测试完整词表、精确扩展名、16 个差异值、临界长度、4 MiB 纯色降级、页边界与最多 256,000 个覆盖区间的稠密示例。

## 独立复验

使用离线缓存的 Flutter 3.50.3、Dart 3.14.3（linux_x64）。合成流生成器只依赖 Dart SDK 和包内源码，输出为二进制，请送到哈希命令，不要在终端直接打印。先核对输入摘要；更换 SDK 后如固定种子序列或 Unicode 表变化，不应直接更新期望值。

```sh
dart pub get --offline
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/syntax_lexer_test.dart
dart --enable-asserts tool/syntax_oracle_stream.dart --inputs | sha256sum
dart --enable-asserts tool/syntax_oracle_stream.dart --spans | sha256sum
```

| 参考流 | 字节数 | SHA-256 |
| --- | ---: | --- |
| 输入 | 24,602,432 | `1eadc83bd5ef34a0a960ccf6ec873d1799bc6b1baff5cb6c0d95de5d4cdf6a70` |
| 样式 | 42,617,854 | `d356ef5b21228791c82102a9bd378653eb6aa42bda89f60f73cc57faa747b23d` |

二进制均为大端。输入先写 u32 份数，再依次写扩展名、原文，各为 u32 单元数及等量 u16。输出按输入顺序，先默认深色再明亮，每组以 u32 区间数开头，每个区间为 u32 起点、u32 终点、u32 ARGB、u16 字重、u8 斜体。未指定写 0；斜体写 1。校验工具不会读取用户文件、请求网络或调用外部进程。

后续接入仍应分别验证：不在逐键输入或绘制中同步扫描；拒绝旧工作区、旧缓冲区和旧正文的迟到结果；组合输入期间保留原有控制器、组合范围和选区；限制稠密区间的实际渲染成本。未实测前不得据此断言真机帧率或软键盘稳定性。
