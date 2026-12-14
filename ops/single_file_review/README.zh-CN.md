# 单文件只读打开：隔离审阅夹具

**这不是 APK 功能。** 这里没有接入 Android 选择器。仅在 0.1.5 的 Flutter UI
副本上，以自有字节、内存工作区和模拟剪贴板测试“用户主动选择一个文件 → 只读查看 → 返回原稿”。
没有读取用户文件、调用系统选择器或申请权限。没有把选择结果当作项目授权、后端可用或运行时能力。

- `readonly-ui.patch`：只应用到下述 UI 副本的 3 个文件，不改仓库中的应用源码。
- `single_file.dart`：测试侧的手势、单轮请求、合成输入、不可变快照和独立查看路由。
- `single_file_test.dart`：校验入口、逐字段拒绝、流读取、撤销和实际工作台交互。
- 仅演示“已读到的一份内存快照”。不表示原文件仍在、仍可读或来自某个已登记项目。
  原始名称、路径、URI、目录内容和提供方异常均不进入工作台。不负责身份验证或权限授予。

## 源码核对

旧版固定为 `4fd6a503b33ec1888824957bfdbbd71735716024`（v0.46.0）。
下列 10 个文件核对了 Git blob；列出的是相关实现位置，不声称执行过 Kotlin 或覆盖整个旧应用。
除特别注明，UI 文件来自 `feature/workspace`，服务文件来自 `runtime`。

| 旧文件与行 | Git blob | 与本次边界的关系 |
| --- | --- | --- |
| `WorkspaceScreen.kt:121–173` | `465929a7381f6a4664776e267af44dcef85c9225` | APK、归档、模板导入与导出；部分入口持久化 URI 访问，不能照用。 |
| `WorkspaceExplorerScreen.kt:99–109,230–246,279–287` | `5fd223dca95863386869c75e4dde98da23e61f23` | 目录与文件分流，文件交出相对路径；不搬用共享存储权限路径。 |
| `feature/navigation/.../TianXuanNavHost.kt:72,332–350` | `eb8c6623f8bd48bb0b60a3c8650c734f39f714d2` | 工程名 + 相对路径进入代码编辑页，不是系统内容 URI。 |
| `CodeEditorScreen.kt:139–153,212–215,343–375,396` | `699864531eac86830fa05492861248c46970945c` | 载入可编辑文本、显式保存及退出保存。 |
| `WorkspaceViewModel.kt:278–294,587–595` | `7fb56df6f3e8a4cafd38351258e00b75139e0862` | 阅读请求绑定 `workspaceManager::openDocument`。 |
| `WorkspaceFileRequests.kt:77–124,139–177` | `af0ec345defef33e37f0fd58b641bafa48aa907c` | 同键不覆盖已载草稿；等待同键写入；旧请求对象不能发布结果。旧版切换会清空旧显示，本次改为保留原工作台。 |
| `WorkspaceFileRequestsTest.kt:47–162`（test） | `b4a8f83c3676fee1f880d2a1c866ed0daaa60fcb` | 保存中继续编辑、失败重试、旧结果和同名重开等回归依据。 |
| `WorkspaceManager.kt:505–506,951` | `baf1abe5b45cf128c7129cf8973d58c9835b7173` | 委托文件服务，读取限额为 4 × 1024 × 1024 字节。 |
| `WorkspaceFileService.kt:26–49,122–159` | `3f55547820cbafe18beb61ec4bd5915cfeb0c6e8` | 已登记工程或 sdcard 的真实文件解析。内容 URI 不应拼进相对路径。 |
| `WorkspaceTextDocument.kt:17–47,74–83,86–111` | `d642d158c1febb9a0348b6f283c695fc026c1517` | 原文件、非跟随属性、fileKey、严格 UTF-8、指定长度及 EOF 检查和写入。新入口没有任意路径或保存能力，不能声称复现 fileKey。 |

预览固定为 `dcd02aa81b62c27e18b6c8481f6bd4b52a484100`。`tablet_app` 树
`d12bf6595426406b70d708bd0a666063dd085f2d`；`flutter/tianxuan_flutter_ui` 树
`e34bcddd820cd95681056b578993ee51f8bdd89e`，导出的 68 个 blob 逐个核对。
下表 `app`、`ui` 分别代表这两个目录。

| 预览文件与行 | Git blob | 现状 |
| --- | --- | --- |
| `app/pubspec.yaml:4–16`、`app/pubspec.lock` | `c7ac506f5ff8245db234f064af56f2a758b68fc2`、`93e24f86a00d71b90b8be31bb068c48d54d55903` | 0.1.5+6；无文档选择器依赖。 |
| `app/android/app/src/main/AndroidManifest.xml:7–28,35–45` | `271d253bb952b3fe495657638011146afbce0e06` | 直接启动 FlutterActivity，PROCESS_TEXT 查询不是选择文件的回调。 |
| `app/lib/main.dart:22–23,42,49–89,102–124` | `c145e2fd488224248f6c4cb13ec53adb342f7851` | 只创建临时示例；计数绑定实例，文案明确“仅操作隔离示例”。 |
| `app/lib/fixture_workspace.dart:17–51,80–106,108–147` | `7aec20a5af5abba722f315b54a62bb733cf18044` | 临时目录、长度前后检查、严格解码并保留 BOM、可写版本。不能通过复制用户文件到该目录实现只读。 |
| `app/lib/task_bridge.dart:4–34` | `17ff45ebfab0954b17cb44b6894ae8b1e7417dc6` | Rust FFI 只校验任务状态转换，不是文件选择桥。 |
| `ui/lib/src/workspace.dart:4–14,55–103,204–275` | `7bf7f3cb41f871c90d554a1fb81df6d9a08680c0` | 文档必须提供 save，缓冲区始终可改，干净草稿直接返回保存成功。只抛保存错误不够。 |
| `ui/lib/src/workspace_views.dart:287–288,325–365,390–403,445–451` | `700f2817cad50212628c7182d34ec7c3f63352e6` | 复制、查找、触控保存、Ctrl/Cmd+S 和状态行。 |
| `ui/lib/src/editor_viewport.dart:14–37,323–352` | `484e0809c9bb13ec8185f62b341021c1e36dec53` | 窄屏菜单复制、正文 TextField 无只读约束。 |
| `ui/lib/src/ide_shell.dart:82–114,173–181,219–225,272–301,447–488` | `4e5d4518e5984c3e2ca5b07f8f5c664c20b14a67` | 按控制器区分工作台；初始刷新、查找焦点、退出与仅移除所属路由。 |
| `ui/lib/src/in_file_search.dart:53–98,175–195` | `435630f38d244c49b547344eab32134cfb932f97` | 内存正文匹配与独立查询框；查询框必须仍可输入。 |
| `ui/test/support/memory_files.dart` | `e16066f8b2e3294267b4ed9274b561167648c77e` | 已有合成读写计数器，用来验证原稿未被读写；不是设备回执。 |

## 逐字段合同与失效条件

1. 只在按钮触发时发出 `choose(ticket)`。每轮是不可重复使用的对象，返回的
   `ticket` 必须是相同实例。`null` 是取消，不能打开流。该对象是进程内关联键，不是系统凭据。
2. `SelectionFacts` 的 10 项全部必填，任何一项未知都拒绝，早于 `open()`。
   它们是本夹具中的宿主观测，不允许用来接受任意外部消息或自行推定权限。

| 字段 | 唯一允许值 | 排除 |
| --- | --- | --- |
| `uriCount` | 1 | 无结果、多选 |
| `scheme` | `content` | file、https 或其他方案 |
| `hasAuthority` | true | 无提供方 |
| `openable` | true | 不确定能否按单个文件读取 |
| `directory` | false | 目录 |
| `tree` | false | 树授权或目录选择 |
| `hasClipData` | false | 附加项或其他未核准来源 |
| `transientRead` | true | 无当次读取依据 |
| `writeRequested` | false | 请求写权限或写通道 |
| `persistenceRequested` | false | 请求或取得持久授权 |

3. `declaredBytes` 可以未知；已知时只接受 0 至 4,194,304，且 EOF 时必须恰好相等。
   `SelectedInput.next(maxBytes)` 每次上限 65,536，累计最多接受 4 MiB；抵达上限时再请求 1 字节以区分 EOF 与超限。
   `null` 代表 EOF，空块、越界块、谎报长度、读取或关闭失败都不能出示内容。获得流后只关闭一次。
   解码严格 UTF-8，保留 BOM、CRLF、空文件和跨块字符；**额外拒绝 NUL** 是本预览的收窄，不冒充旧版限制。
4. 任一轮次、所属控制器、当前标签、草稿、选择端口或当前路由变动使待选结果失效。
   等待时监听原工作台及当前文本，哪怕变动后又改回也不接受；无关通知也可能保守地取消一次选择。
   取消期间若流已开则尝试关闭，返回迟到或提供方不支持立即中止也不能发布；不承诺底层阻塞已中止。
5. 快照只提供 `单文件 · 只读` 下的 `所选文本.txt` 一个虚拟条目，重新打开只返回内存内容。
   新路由自持控制器；返回、关标签或更换宿主后释放所属查看页，不覆盖原工作台。
   不设置 RuntimeEvidence，不接示例计数器。释放引用不等于内存安全擦除；用户主动复制的文本由剪贴板另行管理，测试使用模拟剪贴板。
6. 候选补丁在文档、控制器和 UI 三层拒绝保存。正文值不可改，允许改变选区；正文菜单限于复制/全选。
   触控保存不出现，Ctrl/Cmd+S 不绑定；保留 IDE 查找、全文复制及窄屏菜单。原可编辑工作区仍能修改、保存。
   这些是应用交互约束，不是操作系统的写保护。

## 最小接入工作（均未执行）

- 宿主单独实现明确手势发起的系统单文档、可打开、本地只读选择。只消费该轮结果中唯一的内容 URI；
  不接受外部启动参数、其他 Intent、列表、树、路径或持久化恢复；不调用持久授权、请求共享存储权限或打开输出流。
  区分提供方声明的可用 flag 和应用实际请求、取得及使用的权限。
  若要求严格本地，真实适配器还须独立核验来源，不把 `content` 当成本地证明。
- 在可信宿主绑定请求与回调，验证全部字段和是否仍有效，先限流再跨平台传输；避免把超大完整对象交给 Dart 后才拒绝。
  Android 活动重建、取消、断开、迟到回调和超时必须有专门验收。不能用 Dart 对象标识直接作为跨进程凭据。
  同尺寸替换和提供方返回的内容一致性不能由本合同证明。
- 应用入口在示例控制器旁提供独立按钮和结果，更新“仅操作隔离示例”的总说明；示例计数保持原义。
  不把按钮直接塞进无界横向滚动的行：错误提示需要有限宽度。
  UI 合并时只迁移只读语义到届时实际的文本控制器，保留已有高亮、选区、查找及快捷键逻辑。
  **不要把此审阅补丁直接应用到更新的 UI 分支。**
- 仍需另验系统选择器与提供方、真实文件、活动生命周期、资源峰值、不同屏幕和 APK。
  4 MiB 边界验证的是读取与解码，不是 4 MiB 的真机渲染性能。未进行 Android、设备或系统授权操作。

## 离线复跑

需要能离线读取固定 Git 对象的仓库、Flutter 3.50.3 / Dart 3.14.3 和已填充的离线缓存。
以下从仓库根目录运行，`tmp` 应在任何工作树之外。只在新建的临时副本应用补丁。

```bash
set -euo pipefail
export GIT_NO_LAZY_FETCH=1 GIT_OPTIONAL_LOCKS=0
base=dcd02aa81b62c27e18b6c8481f6bd4b52a484100
tree=$(git rev-parse "$base:flutter/tianxuan_flutter_ui")
test "$tree" = e34bcddd820cd95681056b578993ee51f8bdd89e
review="$PWD/ops/single_file_review"
tmp=$(mktemp -d)
git archive "$tree" | tar -x -C "$tmp"
git ls-tree -r "$tree" | while read -r mode kind blob path; do
  test "$kind" = blob
  test "$(git hash-object "$tmp/$path")" = "$blob"
done
cd "$tmp"
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then exit 1; fi
git apply --check "$review/readonly-ui.patch"
git apply "$review/readonly-ui.patch"
cp "$review"/single_file{,_test}.dart test/
dart pub get --offline
sha256sum pubspec.lock
dart format --output=none --set-exit-if-changed lib/src/{workspace,workspace_views,editor_viewport}.dart test/single_file{,_test}.dart
dart analyze --fatal-infos test/single_file{,_test}.dart lib
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/single_file_test.dart
flutter --no-version-check test --no-pub --concurrency=1 -r expanded --test-randomize-ordering-seed=240015
```

本次 UI 副本生成的 `pubspec.lock` SHA-256 是
`9af1eba6fad60a1a3b9c205f2d627ca388342b06ae0e107811776892a39dc720`，不是应用锁文件。
本次在仅有回环接口的隔离环境运行，格式、分析和独立补丁重放一致性通过。
单文件 54 项通过（37 项合同/控制器、17 项 widget）；全 UI 乱序种子 240015 共 212 项通过（原有 158 项 + 上述 54 项；合计 20 个测试文件）。
