# WebChat：在原生应用里核对待确认会话

基于 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 与 [e5fc993 内置资源](WEBCHAT_RECEIPT_ASSETS.md)。此前已有[断线保护](WEBCHAT_RECONNECT_ASSETS.md)、[停止回执分类](WEBCHAT_CANCEL_RECEIPT.md)和[发送结果待确认](WEBCHAT_RUN_RECEIPT.md)，但提示只说“请在天玄应用中查看”，没有告诉用户该去哪里、找哪条会话。

## 用户可以怎么核对

仅当当前会话有首次待确认时间时，[聊天面板](src/components/ChatPanel.tsx)给出默认折叠的“在天玄应用中核对”：

1. 在运行天玄的设备上打开「对话」（天枢），点顶栏「会话列表」。平板也可直接看已展开的会话栏。
2. 按当前会话已有信息，在「项目」或「最近」找对应标题。标题相同、被截断或已改名时，对照最近消息和会话状态。
3. 未显示运行状态不代表任务结束。仍不能确认时请勿重发。展开说明、恢复连接和查看会话都不是网页端的任务回执。

页面保留原来的状态原因和操作限制。同时标明“本页首次待确认”的浏览器本地日期时间，而非宿主开始、完成或会话更新时间。网络仍断开时加独立提示。单纯离线而没有待核验任务、正常运行和已知等待审批时，不显示这组说明。

## 逐字段依据

| 输入 | 原版证据与处理 |
| --- | --- |
| 中文导航入口 | [宽窄屏导航](../feature/components/src/main/java/top/wkbin/tianxuan/ui/components/RuntimeNavRail.kt#L143-L182)对应[「天枢」「对话」「AI 对话」](../feature/components/src/main/res/values/strings.xml#L2-L19)。[顶栏](../feature/chat/src/main/java/top/wkbin/tianxuan/ui/chat/ChatTopBar.kt#L136-L195)的标题与列表按钮都可唤出[会话列表](../feature/chat/src/main/res/values/strings.xml#L399)。[平板展开常驻栏，窄屏使用抽屉](../feature/chat/src/main/java/top/wkbin/tianxuan/ui/chat/ChatSessionsPane.kt#L81-L131)。不把 WebChat 的「智枢会话」当作 Android 入口。 |
| `conversation.workspace` | [桥的会话序列化](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L486-L493)已包含该字段，本次只补[前端可选类型](src/types.ts)。原生[分区逻辑](../feature/chat/src/main/java/top/wkbin/tianxuan/ui/chat/SessionsSideDrawer.kt#L66-L118)按是否为空白区分：非空白进「项目」，空白进「最近」，历史孤立项目仍有分组。网页仅判空白，使用 Unicode Z 类、U+0009–000D、U+001C–001F，不用 JS trim 处理 U+FEFF。缺失或类型错误时两处都提示，不推断路径、项目登记名或权限。 |
| `conversation.title` | 按[原生标题和状态显示](../feature/chat/src/main/java/top/wkbin/tianxuan/ui/chat/SessionDrawerItem.kt#L91-L101)与[中文资源](../feature/chat/src/main/res/values/strings.xml#L139-L141)，空白字符串用「新任务」。缺失、错误类型、非空白但含控制符或孤立代理项等无法安全展示的标题，不给出名称。合法标题按最多 64 个 Unicode 码点展示前缀，超长加省略号，使用 React 纯文本和 bdi 隔离方向，不解释为 HTML。该提示不读取消息正文、草稿、审批内容或任务号，不输出工作区路径。标题只是定位线索，不是唯一身份。 |
| `unresolvedSince`、`unresolvedReason`、`offline` | 仍由[现有页面](src/App.tsx)和[内存状态](src/taskUiState.ts)提供。断线、发送不确定、停止请求已收到、未找到对应记录、停止结果未知共用说明，但保留各自原文。原生会话项在 IDLE 和 COMPLETED 时都不显示状态文字，因此网页不凭“没看到运行标记”宣布成功。 |

## 离线复核

Node 24.24.0、TypeScript 5.9.2，使用原冻结依赖在 `webchat/` 运行：

```sh
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

先把同一份[React 静态渲染测试](tests/taskPanel.test.ts)放入 e5fc993 生产源码副本，113 项中原有 109 项通过、新增 4 项失败。修改面板、可选类型和[样式](styles.css)后 113/113 通过，0 失败、0 跳过，两项类型检查通过。覆盖 5 种待核验原因、分区空白差异、缺失/畸形字段、标题转义/截断、断线叠加、无待确认任务时不显示及原有按钮禁用状态。

另检查新增说明组件及标题函数的 TypeScript 语法树：仅使用 details、summary、ol、li 和 bdi 元素，除 className 外无元素属性，没有事件绑定、外链、请求或自动跳转。切换待确认会话时更换折叠区的 React key；样式限制高度并允许内部滚动。App、API、任务状态、实时 hook、依赖锁和 Android 资源均未修改。此步没有浏览器或设备实测，不提供持久任务读取、自动解锁或重放；Android 资源另步同步核对。
