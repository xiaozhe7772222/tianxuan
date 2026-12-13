# 天玄 Flutter IDE 组件

这是 v0.46.0 的独立 UI 迁移切片，不是完整 Android 应用。宿主负责真实工作区、进程、WebView、模型、Git、服务和所有权限；此包不访问网络，不请求 root，不启动外部进程，也不提供假终端。没有注入的工具不会显示入口。

## 接入

依赖为 Flutter 和与平板宿主一致的 material_ui 1.13.0。宿主应在 StatefulWidget 的 initState 或持久状态容器中创建控制器，不能每次 build 重建。下例中的 files 由宿主实现 WorkspaceFiles：

```dart
final controller = WorkspaceController(project: projectName, files: files);
final shell = IdeShell(controller: controller);
```

- 项目根目录用空字符串表示。list 返回 DirectorySnapshot；每个 WorkspaceEntry 只有单级名称，禁止绝对路径与穿越，不得改写空格或隐藏文件名。open 返回已验证的 WorkspaceDocument；save 必须在宿主侧核对版本、项目注册、授权、真实路径、文件身份及 UTF-8 限额，原子提交并返回新版本。普通 writeFile 不能替代版本化写入。Dart 侧无法代替 Android 的安全边界。
- 跳转 WorkspaceExplorer 时用 controller.browse(initialPath) 指定目录；无明确新路径时保留当前目录。跳转 CodeEditor 时调用 controller.open(relativePath)。仅接受项目内相对路径。若旧客户端带来 Linux 绝对路径，须先由可信宿主核对注册目录再映射，不能只截掉前导斜杠。
- 打开文本后可查看“草稿对比”。这是上次成功读取或保存的内存快照与当前草稿的逐行差异，不访问磁盘或 Git，也不会替用户保存。与外部写入冲突时仍保留旧快照和本地草稿，不能据此断言磁盘内容。成功保存时更新基线，保存期间继续输入的内容仍显示为新增编辑。空文件、CRLF、末尾换行分开处理；只折叠未修改的上下文。
- 对比只在面板可见时计算。每侧最多 131,072 个 UTF-16 代码单元和 2,500 行，去掉共同前后缀后 LCS 矩阵上限 300,000 个单元。超限明确提示不生成对比，不能将其当作“无变化”，也不影响编辑与保存。编辑器自身仍受独立的 4 MiB UTF-8 限制。
- 编辑器选项提供自动换行、字号缩放、恢复字号和复制全文；支持双指缩放。默认 13sp、范围 10–28sp，默认不换行并横向滚动。每个文件在打开期间保留独立字号、换行偏好和横纵滚动位置。分屏或折叠文件栏改变可用宽度后，活动标签重新滚入可见范围。这些 UI 状态不写入项目，不声明进程重启后可恢复。
- 点工作区工具栏放大镜或按 Ctrl+P / ⌘P 打开当前目录和项目内已打开的文件。输入内容仅用于筛选名称和路径，不递归扫描，也不当作路径执行。↑↓ 选择，Enter 打开，Alt+↑ 或空查询时退格返回上一级，Esc 取消。触摸和软键盘的“前往”也能选取。Tab 聚焦 IDE 操作可查看提示，Esc 收起提示，触屏长按只查看不激活。文件行显式按 Enter 或空格打开后可直接编辑。详见 [IDE 状态与验收边界](docs/ide-state-audit.md)。
- 点编辑栏的“文件内查找”或按 Ctrl+F / ⌘F，在当前文件（包括未保存的改动）内逐字查找，区分大小写。上下按钮、Enter / Shift+Enter 可循环定位，计数提示里有逻辑行列。行从 1 开始，只在 LF 后增加，独立 CR 不换行；列按 UTF-16 单元计。Esc、返回或关闭后选中当前命中，不改正文或自动保存。按 Ctrl+P / ⌘P 则按文件名和路径找文件。
- 点左侧行号、在编辑器选项选“跳转到行…”或按 Ctrl+G / ⌘G，输入有效行号后可前往该行开头。软折行不重复编号，文件末尾的空行可跳转。Esc 或返回可取消，不改稿件。
- 使用 IdeSurfaces(chat: ..., terminal: ..., browser: ..., diff: ...) 注入宿主部件。每个构建器接收上下文和 IdeSession（project、path、visible）。首次选中才挂载；隐藏时暂停动画、触摸、焦点和读屏，宿主须同步暂停平台视图渲染。浏览器历史优先由 browserBack 消费；退出浏览器不等于销毁浏览器会话。切勿把聊天内嵌终端接到受保护的访客入口。
- 退出宿主用 onExit；首次返回先收起工具或向上切换目录，遇到未保存编辑逐项确认，保存失败不关闭。确认框内的完整相对路径和按钮可一起滚动；短窗下向上滑动可查看其余操作。切换项目也必须先检查 controller.hasUnsaved。控制器由宿主 dispose，不能在后台写入期间销毁。标签页草稿只保存在内存，不承诺进程被杀后恢复。
- 未保存提示只适用于打开时的工作区、标签和正文。宿主更新新稿后，旧提示失效，需要重新确认。保存已发出时仍可继续编辑；期间改动正文或切换标签，已确认的写入照常完成，但不自动关闭或退出。
- 可用高度至少 146dp 时，宽度 600dp 以下为单面板、底栏；窄窗输入法弹出时切换为顶栏菜单。600–839dp 使用 88dp 侧栏。840dp 起常驻 240dp 文件栏，可折叠。编辑器和工具同时展示要求剩余内容宽度至少 720dp。新 IDE 的阈值借用原有度量，但不声称旧版已有同样的 IDE 入口。
- 可用高度低于 146dp 时，项目操作和面板按钮移入左侧 48dp 可滚动工具栏。上下滑动可切换面板、折叠或展开文件栏。宽屏文件栏相应缩至 192dp，保留原有三栏分屏边界。

## 运行环境证据

点 IDE 工具栏搜索旁的运行环境图标，可查看首选权限、生效权限、后端、项目读写与 PTY。默认没有检测结果和刷新按钮。宿主可传入按工作区绑定的 `IdeRuntimeStatus`，也可单独嵌入 `RuntimeCapabilitiesPanel(evidence: snapshot)`。查看不触发授权或安装；仅在宿主明确注入只读刷新回调时才允许手动请求新报告。接入示例、字段契约及旧版路由见 [运行环境证据矩阵](docs/runtime-evidence.md)。

## 编辑器着色

当前文件使用明亮配色，支持通用代码、JSON 与 Markdown。首次打开非空稿即在后台解析；修改正文后停顿 500 毫秒再着色。组合输入使用 Flutter 原有下划线。点“编辑器选项”可查看状态。超过 512,000 个 UTF-16 单元、超过 1,024 个着色区间或解析不可用时整稿显示纯文本，不截断内容，不影响手动保存。详见[编辑与降级验证](docs/syntax-editor.md)和[原版词法对照](docs/syntax.md)。

## 验收

```sh
flutter pub get
dart run tool/check_routes.dart /path/to/v0.46.0
dart tool/check_runtime_labels.dart /path/to/v0.46.0
dart analyze --fatal-infos lib test tool
flutter test --no-pub -r expanded
```

路由来源与范围见 [导航账本](docs/navigation.md)。17 个 feature 模块的具名与无名输入见 [静态字段索引](docs/feature-state/README.md)。测试夹具只在 test/，包括迟到回包、并发保存、空稿、外部冲突、窄窗输入法、硬键盘快捷键、浏览器返回及隐藏面板状态。云端组件测试不能替代 ARM64 平板上触摸、旋转、IME、WebView 和 PTY 的实测。
