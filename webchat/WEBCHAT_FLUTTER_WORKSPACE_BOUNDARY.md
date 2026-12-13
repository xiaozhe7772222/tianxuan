# 工作区编辑：WebChat 与 Flutter 预览的边界和本地联合核验

**结论：两条编辑链路没有接通。** WebChat 使用 v0.46.0 Android 宿主的 HTTP 工作区接口；0.1.5 Flutter 预览使用新建的隔离临时目录。预览能读写这份合成示例，不等于能操作现有天玄项目。仅 Flutter 组件测试中的 `MemoryFiles` 是内存替身，不能把预览本身描述为纯内存，也不能把 WebChat 的静态资源验证算入预览 APK。

## 固定输入

[95 个文件的原始字节清单](WEBCHAT_FLUTTER_WORKSPACE_SOURCES.tsv)分三棵树，不要求同一提交同时包含三者。路径均相对于各自源码根目录。列为 `layer / sha256 / bytes / path`。

| 层 | 来源 | 核对范围 |
| --- | --- | --- |
| `host046` | [v0.46.0，4fd6a503](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) | 6 个与工作区身份、文件服务、静态页面及 HTTP 直接相关的 Kotlin 文件，111685 字节 |
| `web18b` | [本分支修正后的页面](WEBCHAT_WORKSPACE_DISCARD_ASSETS.md) | 38 个源码、配置、测试及校验输入，加 3 件内置静态资源，675308 字节。不含依赖目录、构建缓存或说明文档 |
| `preview015` | [0.1.5+6，dcd02aa8](https://github.com/xiaozhe7772222/tianxuan/tree/dcd02aa81b62c27e18b6c8481f6bd4b52a484100) | 20 个 Dart 库文件、23 个测试及其支持文件、2 个 pubspec、应用 Gradle、主 Manifest 和 Rust ABI 源文件，合计 48 个、390023 字节 |

预览这 48 项与冻结输入的 SHA-256 逐项一致，组件 `lib/`、`test/` 也与 UI15b（`46e338d`）逐文件相同。预览输入清单没有 `webchat/`、`app/src/main/assets/webchat/` 或 `tablet_app/android/app/src/main/assets/webchat/` 项。此处只核对输入，不从输入清单推断最终 APK、安装、签名或设备状态。不计入后来的独立语法模块或尚未进入该基线的编辑器改动。

## 入口和责任边界

- **WebChat**：[api.ts](src/api.ts#L24-L65) 调用 `/webchat/api` 下的接口。旧宿主 `runtime/src/main/java/top/wkbin/tianxuan/runtime/` 下的 [WebChatBridgeServer.kt](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L403-L484) 提供列表、读、写、下载；同文件 180–196 行从 `assets/webchat` 提供静态页。浏览器只看到协议字段，不持有原生文件句柄。
- **Flutter 预览**：以下 Dart 路径以预览提交为准。[main.dart 21–33、49–64、94–126](https://github.com/xiaozhe7772222/tianxuan/blob/dcd02aa81b62c27e18b6c8481f6bd4b52a484100/tablet_app/lib/main.dart#L21-L64) 创建 `FixtureWorkspace`，经 `FixtureEvidenceFiles` 传入单项目 `WorkspaceController`，挂载 `IdeShell(controller: controller)`。没有注入 WebChat、外部项目、终端或浏览器实现。创建失败显示错误，不回退到现有项目。
- **隔离示例**：[fixture_workspace.dart 17–76](https://github.com/xiaozhe7772222/tianxuan/blob/dcd02aa81b62c27e18b6c8481f6bd4b52a484100/tablet_app/lib/fixture_workspace.dart#L17-L76) 在 `Directory.systemTemp` 下新建临时目录，写入合成 `README.md` 和 `src/main.rs`。固定项目名“示例工作区”不是安全身份。检查相对路径、链接和根边界，列表排除链接与暂存目录，最多 1000 项并标记截断。未实际执行这些文件操作。
- **观察与原生策略**：`tablet_app/lib/fixture_evidence.dart:8–35,43–127` 的绑定、尝试标记、结果种类只用于观察；停止观察不撤销文件提供者。`main.dart:66–82` 仅计成功打开和文本改变后的提交，不把开始、无变化替换或失败计作写入。`tablet_app/lib/task_bridge.dart:5–35` 与 `rust/android-bridge/src/lib.rs:20–33` 只对应 ABI 版本和任务状态转移判定，不提供工作区能力。
- **组件接口**：下表 Dart 短路径以 [flutter/tianxuan_flutter_ui/lib/src/](https://github.com/xiaozhe7772222/tianxuan/tree/dcd02aa81b62c27e18b6c8481f6bd4b52a484100/flutter/tianxuan_flutter_ui/lib/src) 为根。`workspace.dart:3–14` 把登记校验、路径规范化、文件身份和提交交给宿主，不能用一次裸路径 PUT 假装实现版本化文档。

## 逐项对照和不能直接互换的字段

| 业务 | WebChat + 旧宿主 | Flutter 预览 | 接通前的缺口 |
| --- | --- | --- | --- |
| 项目和入口 | `workspace.root.path`、`workspace.workspace.rootPath` 为 `/workspace`；根行 `name` 为登记名，`path` 为 `project.linuxPath` | `WorkspaceController(project, files)` 绑定项目和提供者；`IdeShell` 以控制器对象标识会话 | 未提供共同的项目身份、登记版本、授权范围或失效通知。不得从显示名、客体路径或首段猜测另一端的身份 |
| 列表 | 请求 `path`，响应 `path, items[]`；子项 `name, path, isDirectory, size`；本页核对单段、原路径和当前批次 | `list(project,directory)` 返回 `DirectorySnapshot(entries,limited)`；每项仅 `name,isDirectory`，根为相对空串。`workspace.dart:30–53,135–179` 拒绝异常段及重名；`workspace_views.dart:93–127` 提示受限 | 旧协议无 `limited`。不完整列表中缺项绝不能直接套用 WebChat 的完整列表失配规则；文件大小不是版本 |
| 路径 | 旧解析器替换反斜杠、裁剪整条路径两端；[子条目保护](WEBCHAT_WORKSPACE_CHILDREN.md)拒绝会被改写的名称 | `workspace.dart:45–53` 允许合法首尾空格和点文件；控制字符、分隔符和驱动器前缀另有规则 | 例如 `␠.abc␠`（两端 ASCII 空格）在组件测试保真，WebChat 不能经旧桥准确定位。必须拒绝不支持的映射，不能偷偷裁剪 |
| 读取 | GET `/workspaces/file` 发送 `path,maxChars=64000`；旧处理器读 `path` 返回 `content`，文件上限 4 MiB 字节，不以 maxChars 截断 | `open(project,relativePath)` 返回 `WorkspaceDocument.text`。`fixture_workspace.dart:80–105` 核对长度、实际字节、实例版本，严格 UTF-8 解码并保留前导 BOM | 旧 GET 不返回文件版本、对象标识或原始字节。不能把文本相同当作同一文件 |
| 编辑和确认 | 单编辑器，切换前确认，目标、批次或内容失效时保留旧稿；[跨项目](WEBCHAT_WORKSPACE_SWITCH.md)另有提示 | 多标签 `EditorBuffer`，内存基线、输入、选择、dirty、saving、fault 按标签保存；`workspace.dart:181–241,277–300` 校验对象身份。`save_prompt.dart:3–75` 关闭决定绑定控制器、标签、草稿和基线 | 不要求两端按钮与标签数相同。要验证过期决定不影响新对象、关闭中的写入和后来的草稿 |
| 保存与回执 | [完整 JSON](src/workspaceWrite.ts#L12-L29)字段 `path,content,append:false`；旧宿主只取路径和正文，允许目标缺失；布尔 `saved:true` 不是版本。回执未知不自动重试 | `WorkspaceDocument.save(text)` 返回新的文档；`workspace.dart:243–275` 比对提交文本、更新基线，后续仍有新稿时返回 false。示例提供者检查实例 revision、同路径在途写、两次旧文本比较和暂存替换 | false 不等于从未提交，true 也不保证外部版本仍在。旧桥缺少带预期版本的条件写；示例比较与替换不能证明跨进程原子性 |
| 容量和编码 | HTTP 完整请求体 2097152 字节，旧原生写正文 4194304 个 UTF-16 单元。读取 4194304 字节，下载另限 67108864 字节 | `workspace.dart:55–78` 正文上限 4194304 个 UTF-8 字节并拒绝孤立代理单元；不含 HTTP 封套 | 不是同一上限。WebChat 下载另走登记查找；Dart 的 `WorkspaceFiles` 没有下载接口。不能据此扩权或降低上限 |
| 事件和错误 | `workspace_changed.path` 只触发原列表刷新，无写者或版本。文件保存存在回执未明状态 | `WorkspaceFault` 为 conflict、limit、nonText、denied、invalidPath、listing、opening、writing；观察计数只说明本次示例结果 | 没有共同的可回放事件流、请求幂等键或可核对的“提交结果未知”事件。不得把本地计数、刷新、HTTP 成功或未见报错当成跨端同步 |

## 最小本地联合核验

### 1. 先核对来源（已执行）

准备三份只读公开源码副本，分别把 `HOST`、`WEB`、`PREVIEW` 指向上述三份源码根目录。以下是 Bash 复核命令，仅比对清单中的已列文件；不是对未列文件的完整性背书。

```sh
set -euo pipefail
manifest="$WEB/webchat/WEBCHAT_FLUTTER_WORKSPACE_SOURCES.tsv"
verify_layer() (
  cd "$2"
  awk -F '\t' -v id="$1" -v count="$3" '$1==id {print $2 "  " $4; n++} END {if (n!=count) exit 1}' "$manifest" | sha256sum --strict -c -
)
verify_layer host046 "$HOST" 6
verify_layer web18b "$WEB" 41
verify_layer preview015 "$PREVIEW" 48
```

### 2. 浏览器分支（已执行，不访问网络）

在带冻结依赖的 WebChat 副本中执行：

```sh
cd "$WEB/webchat"
node --experimental-strip-types --test --test-name-pattern='^workspace ' tests/taskEntry.test.ts tests/taskPanel.test.ts
node --experimental-strip-types --test tests/workspaceBoundary.test.ts
```

第一组 79/79（根 12、子项 14、读取 9、保存 8、容量逻辑 5、容量展示 2、目标 13、跨项目 11、丢弃 5），第二组边界夹具 16/16，均零跳过。两组包含在已有全量 192 项中，不重复计数。

另用真实 `prepareWorkspaceWrite` 和合成路径 `/workspace/demo/a.txt` 复核，不调用 API。正文 `a` 重复 2097152 次后 JSON 为 2097212 字节；正文 `🙂` 重复 1048576 次后 JSON 为 4194364 字节，浏览器均拒绝，按 Dart 代码两者都在正文上限内。孤立高代理单元 `U+D800` 的 JSON 为 66 字节，在本次固定版本中仅凭容量会通过，Dart 代码则判 nonText。此处未验证旧 Kotlin 的实际解码或落盘结果，不据此断言无损或损坏。

### 3. Flutter 最小内存组（计划，未在本次执行）

在同一预览提交的隔离测试副本中，预先准备好 SDK 与缓存；不启动 `tablet_app`，不读取现有工作区。以下两个文件均注入 `test/support/memory_files.dart`，不创建预览的磁盘示例。

```sh
cd "$PREVIEW/flutter/tianxuan_flutter_ui"
flutter test --no-pub test/workspace_test.dart test/save_review_test.dart
```

核对：目录 A→B→A 迟到回调、异常路径与空白文件名、关闭后同名重开、写入中继续编辑、冲突保稿、UTF-8 边界、同名控制器替换、修改后撤回、确认和写入途中切标签。内存替身以旧文本比较，不验证真实版本回绕、文件系统边界或持久化。不能合并报告为一次端到端通过。

### 4. 将来接线时的最小验收（缺失，非已实现接口）

使用同一组无用户内容的合成身份和确定性时序，在两端分别注入测试替身，核对结果，不把两套状态强行压成一个布尔值：

1. 同名项目替换、别名和共享目录：旧对象的点击或决定不读写新项目，不靠拼接路径恢复身份。
2. 完整列表缺项、受限列表缺项、列表失败分别测试；仅能确认的失配阻止旧写入。文件名必须逐字保真，否则拒绝，不把裁剪值写到同名兄弟文件。
3. 旧版本冲突、同内容替换、写中继续编辑、回执丢失：新稿不丢、不自动重发，分别核对是否提交、提交了哪一版、当前草稿是否仍有修改。
4. 用相同原文分别量算 UTF-8 正文、UTF-16 单元和完整 JSON 请求体；保留 BOM、拒绝不能无损传递的文本。不得把没有 HTTP 的 Flutter 字节限制直接复用于 HTTP。

当前没有共同的生产工作区提供者、宿主授权及条件写协议、两端共用的版本和回执核对、或同一真实 APK 的集成证明。上述计划不接入任何真实端点或设备，不改变这项结论。
