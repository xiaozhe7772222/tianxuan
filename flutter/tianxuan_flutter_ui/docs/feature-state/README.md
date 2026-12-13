# v0.46.0 · feature 主源码字段与状态索引

[固定源码](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024/feature)的 17 个 feature 模块，范围严格限于 `feature/*/src/main/**/*.kt`。GitHub 递归树未截断，252 个文件共 3,880,256 字节，逐个 Git blob 与发布提交一致。这不是仓库所有模块、资源、测试或变体的清单，也不是 11,932 个独立的 UI 状态。

**这是全量静态语法索引，不是人工逐行审阅、运行时类型推断、移植完成率或实机验收。** Kotlin 2.3.20 编译器 PSI 离线解析所有 252 个文件，拒绝任何语法错误。解析时仅移除 workspace/SyntaxHighlighter.kt 的 UTF-8 BOM，原始 Git blob 核对保留 BOM。StatusColors.kt 只有无参函数；该 SyntaxHighlighter.kt 只有别名。二者仍在来源表中，具名条目为 0。

## 读取

- [sources.tsv](sources.tsv)：文件编号、模块、原始相对路径、Git blob 与具名条目数。编号为字符串（例如 001），不是数据库主键。
- 每个模块各有一张表。按编号、1 开始的行列（列按 UTF-16 代码单元）定位原文，owner 是包内词法上下文，不能当作唯一标识。相同名称可以出现在不同作用域。name 保留源码标识符；mode 是 val、var、vararg 或未声明；explicit_type 只写显式类型，空白归一化，缺失填 -，不补猜测类型。binding 记录 by、初始化、getter 或默认值的存在性，不抄运行时数据、密钥或初始文本。
- 分类：顶层属性 253、类或对象成员属性 889、构造属性 816，合计 1,958；局部属性 4,059；具名函数入参 3,878、构造器普通入参 37、命名函数类型槽位 91、Setter 参数 1、Lambda 入参 1,263；枚举项 273；解构项 162、for 变量 54、catch 参数 156。合计 11,932 个具名语法节点。属性不一定对应实际 JVM 字段。
- [unnamed.tsv](unnamed.tsv) 单列 516 个无名函数类型槽位和 48 个解构容器（42 个 Lambda、6 个 for）；它们不重复计入具名条目。保留起点、首个 UTF-16 码元和源码跨度。未写出的隐式 it 与编译器生成字段不是显式声明。
- state_calls 是辅助定位标记。按词法上溯到最近的属性、参数、枚举或解构项；若先碰到具名函数或解构容器则不穿透。只记录源码中以 remember 起始，或确切名为 collectAsStateWithLifecycle、collectAsState、observeAsState、produceState、StateFlow、SharedFlow、MutableStateFlow、MutableSharedFlow、derivedStateOf、mutableStateOf、mutableIntStateOf、mutableLongStateOf、mutableFloatStateOf、mutableDoubleStateOf、mutableStateListOf、mutableStateMapOf、mutableStateSetOf、asStateFlow、asSharedFlow、stateIn、shareIn、koinViewModel、viewModel、snapshotFlow 的调用。共 2,228 个调用分布于 1,687 个具名条目。未标记不代表无状态，标记也不保证某个调用在运行时执行。类别、显式类型列和调用标记可交叠。

| 模块 | 文件 | 具名条目 | 非局部属性 | 局部属性 | 显式类型 | 带状态调用标记 |
|---|---:|---:|---:|---:|---:|---:|
| [a2uipoc](a2uipoc.tsv) | 5 | 91 | 11 | 23 | 45 | 5 |
| [browser](browser.tsv) | 7 | 196 | 54 | 44 | 103 | 29 |
| [chat](chat.tsv) | 66 | 2990 | 416 | 978 | 1442 | 289 |
| [components](components.tsv) | 13 | 1205 | 127 | 486 | 510 | 72 |
| [custom_iteration](custom_iteration.tsv) | 5 | 56 | 25 | 7 | 42 | 5 |
| [developer](developer.tsv) | 5 | 238 | 54 | 82 | 114 | 94 |
| [git](git.tsv) | 10 | 571 | 84 | 197 | 252 | 23 |
| [home](home.tsv) | 8 | 320 | 87 | 119 | 172 | 37 |
| [knowledge](knowledge.tsv) | 5 | 100 | 20 | 25 | 55 | 30 |
| [navigation](navigation.tsv) | 6 | 117 | 17 | 30 | 49 | 18 |
| [onboarding](onboarding.tsv) | 4 | 176 | 55 | 59 | 57 | 60 |
| [preview](preview.tsv) | 1 | 65 | 1 | 25 | 35 | 16 |
| [settings](settings.tsv) | 71 | 3268 | 507 | 1126 | 1481 | 642 |
| [terminal](terminal.tsv) | 8 | 391 | 40 | 118 | 226 | 51 |
| [theme](theme.tsv) | 5 | 255 | 169 | 58 | 49 | 5 |
| [workflow](workflow.tsv) | 11 | 867 | 89 | 325 | 403 | 104 |
| [workspace](workspace.tsv) | 22 | 1026 | 202 | 357 | 430 | 207 |
| **合计** | **252** | **11932** | **1958** | **4059** | **5465** | **1687** |

## 独立复核

在 Flutter 包目录、已安装 Git 和 Dart 的环境中执行：

```sh
dart tool/check_feature_state.dart /path/to/unmodified-v0.46.0
```

命令不请求网络，不调用 Android 或 Kotlin 编译器。它按原始 Git 字节核对完整路径集合和每个来源，核对 [index.lock.tsv](index.lock.tsv) 的 19 张表、每个文件的条目数、具名标识符与唯一坐标、匿名槽位起点及总数。需使用原始 LF，不能先经 Windows 换行转换。它不会重跑 PSI 或证明每一项已经移植。索引与工具都在 docs/、tool/ 下，未被列为 APK 资源或运行时依赖。

举例：代码编辑器的 232 号文件中，openedPath、contentRevision、isDirty、isSaving 属于订阅的局部状态；wordWrap 与 editorFontSizeSp 属于可恢复的 UI 状态。迁移这些值前还要核对读取失败、外部冲突、编辑时序和保存后的返回条件。索引中的名称相同不等于具有相同行为。
