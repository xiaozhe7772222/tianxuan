# WebChat 根项目：只打开登记名与路径能逐字核对的目录

这里修复的是浏览器**误选项目**的风险，不是新增项目登记、目录权限或共享入口。依据 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 宿主和 [878b6f1 前端](https://github.com/xiaozhe7772222/tianxuan/blob/878b6f1/webchat/src/App.tsx#L306-L324)。[离线边界夹具](WORKSPACE_BOUNDARY_FIXTURES.md)使用的独立登记表是合成输入，实际根列表没有这张表。

## 哪个字段决定打开什么

| 环节 | 上游源码 | 可核实的含义 |
| --- | --- | --- |
| 初始位置 | [WebChatBridgeServer.kt 244–247](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L244-L247) | `workspace.workspace.rootPath` 和 `workspace.root.path` 都是 `/workspace`。 |
| 登记与目录 | [WorkspaceManager.kt 198–242](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L198-L242)、[546–560](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L546-L560)、[920–953](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L920-L953) | 登记名 `entity.name` 与实际目录 `entity.path` 分开。允许指定子目录和共享存储；`linuxPath` 由目录计算，为 `/workspace/…` 或 `/sdcard/…`，末段不一定是登记名。 |
| 根列表 | [WebChatBridgeServer.kt 421–439](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L421-L439)、[types.ts 47–57](src/types.ts#L47-L57) | 响应 `path=/workspace` 和 `items[]`。每项 `name=project.name`、`path=project.linuxPath`（不是 `entity.path`）、`isDirectory=true`、`size=project.sizeBytes`。客户端类型中 `size` 可选，不参与身份判断；没有独立登记快照或稳定 ID。 |
| 后续列表 | [WebChatBridgeServer.kt 440–455](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L440-L455)、[540–556](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L540-L556) | 宿主替换反斜杠、去首尾空白和末尾斜杠，要求 `/workspace/` 前缀；把首段当**项目名**，其余当相对路径。返回的子项 `path` 用这个项目名和相对路径构造，`name` 是子条目名，另带 `isDirectory` 和 `size`。 |
| 列举、读取与保存 | [WebChatBridgeServer.kt 457–470](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L457-L470)、[WorkspaceFileService.kt 52–90](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L52-L90)、[122–158](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L122-L158) | 普通名称查登记并验证目录、可读性、关联状态与规范路径边界。精确小写 `sdcard` 是特例，直接解析共享根并检查可读性。它不等于根列表返回的 `/sdcard/…`。 |
| 下载与新会话 | [WebChatBridgeServer.kt 472–484](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L472-L484)、[265–271](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L265-L271)、[550–553](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L550-L553) | 下载另查登记、规范路径和文件大小；新会话仅传入查到登记名的路径，否则用空值。两处都不能从文件服务的共享特例推导权限。 |

[根列表生成](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L154-L196)可能发现、登记目录并过滤实际父目录；[发现逻辑](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceProjectIndex.kt#L90-L105)排除保留名。此次**客户端判别**仅用已有响应，不追加请求；不代表宿主原有 GET 一定没有副作用。

## 复现与修正

旧版[点击](https://github.com/xiaozhe7772222/tianxuan/blob/878b6f1/webchat/src/App.tsx#L829-L832)直接使用条目路径；[新会话](https://github.com/xiaozhe7772222/tianxuan/blob/878b6f1/webchat/src/App.tsx#L430-L439)仅保留首段。以下均为合成响应：模拟点击后列表成功，再从草稿发送，记录请求字段，不接触真实项目。

| 点击行 `name → path` | 同表另一行 | 旧版查询 | 旧版新会话 `workspace` |
| --- | --- | --- | --- |
| `alias → /workspace/demo` | `demo → /workspace/other` | `/workspace/demo` | `/workspace/demo` |
| `child → /workspace/parent/child` | `parent → /workspace/elsewhere` | `/workspace/parent/child` | `/workspace/parent` |
| `demo → /workspace/demo` | 无 | `/workspace/demo` | `/workspace/demo` |

前两例可能解析到另一登记名；现在点击不发请求，仍在根目录，之后新建草稿不带该工作区。第三例照常使用原值。

- [判别器](src/workspaceRoots.ts)仅在根列表逐项核对：目录标志严格为真，名称与路径在本批各唯一，且原始路径必须是 `/workspace/` 后恰好一段、逐字等于登记名。按[文件服务 179–181](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L179-L181)的 UTF-16 单元规则预筛：1–64 单元，首位字母或十进制数字，之后还允许 `._-`。浏览器与宿主的 Unicode 数据版本可能不同，最终仍由宿主判断。
- 别名、多级目录、共享存储、保留入口、重复或异常行显示名称和简短原因，引导到天玄应用查看。无效名称以“未识别项目”代替；提示不展示原始路径、文件内容或内部 ID。既禁用按钮，也校验点击是否来自当前批次、当前行且状态可用；不信任响应中自带的状态标记。根响应异常或请求失败时撤下旧条目，提示刷新，区别于已核对的空列表。
- 不纠正大小写、归一化 Unicode、解码百分号、裁掉斜杠或猜测登记名。不把 `/sdcard/…` 转为 `/workspace/sdcard/…`，也不把别名替换进路径。普通 `SDCard`、`sdcard-docs`、项目内名为 `sdcard` 的子目录照常处理。合成的非根共享列表继续原样传递合法文件路径，**并非**旧宿主启动时提供该入口或所有操作均获准的证据。
- 范围止于根列表与被替换的旧点击。未改子目录路径规则、编辑与保存协议、会话绑定算法、宿主、权限或沙箱。没有新增身份快照，不能保证登记在点击前后不变，也不验证真实文件系统。

## 离线复验

在已有冻结依赖的 `webchat/` 下，Node 24.24.0、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test --test-name-pattern='workspace roots:' tests/taskEntry.test.ts tests/taskPanel.test.ts
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

同一批测试放回未改的 878b6f1 生产源码，138/149 通过，11 项失败；原有 137 项及非根共享路径对照通过。修正后新增聚焦 12/12、全量 149/149，零跳过，两次类型检查通过。入口测试使用真实 App 和模拟 hooks、请求与响应，界面测试使用 React 静态渲染；不是浏览器、真实宿主、平板或 APK 测试。Android 内置资源须另步同步验证。
