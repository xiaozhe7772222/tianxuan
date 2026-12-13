# v0.46.0 导航账本

基线为 xiaozhe7772222/tianxuan @ 4fd6a503b33ec1888824957bfdbbd71735716024。这里只迁移了**路由载荷类型**，不能把类型定义当成已迁移的屏幕、Android 服务或 APK。路由对象不是访问权限，不能直接用外部传入的参数打开文件、启动工具或执行工作流。

- docs/routes.json 按 Kotlin 声明顺序列出 49 个目的地。每条包含声明行、注册行、Compose 接收函数的文件与行号、Dart 类型、参数名、Kotlin 类型与对应的 Dart 默认表达式（JSON null 表示必填，字符串 "null" 表示默认空值）。
- lib/src/destinations.dart 保留 4 个独立根栈和 8 个有参类型的 14 个参数；上传来的工作流变量复制后只读。没有把旧导航库序列化字节当作 Dart 路由格式。
- 在包目录执行 dart run tool/check_routes.dart /path/to/v0.46.0。校验器按固定源码形式解析，对照原始声明、注册行、目标函数、Dart 类型和参数默认值；遇到不支持的参数、重复目标、未解析函数或清单差异即返回失败。Flutter 侧运行 flutter test test/destinations_test.dart。

## 启动和返回契约

1. app/src/main/java/top/wkbin/tianxuan/MainActivity.kt:142–150、315–319 在引导状态加载前保留启动画面。随后进入 OnboardingScreen（系统设置、模型设置）或四栈宿主。通知权限与常驻服务有独立生命周期。GuestTerminalActivity 是独立的受保护手动入口，既不是第五个栈，也不应出现在聊天内的终端面板。
2. TianXuanNavHost.kt:124–214 把 Chat、Browser、Settings 的拥有者放在 Activity 级。Home、Agent、Workspace、Settings 各留自己的返回栈；重复栈顶不再压栈，失活入口不接收触摸；返回不弹掉各自根。工作流通知进入 Agent 栈并保留 executionId；日志通知和 Agent 设置进入 Settings 栈。不能因横竖屏变换重建控制器、重新执行命令或重复消费通知。
3. HomeStarGateNavigator.kt 将 agent/workspace/settings 切到主栈；git 必须先选项目，terminal/workflow/browser 为当前入口的子页面。设置搜索的工作台目标会切到 Workspace 栈，搜索结果不是新的根栈。三类 Agent 设置入口共享 AgentSettingsScreen，需区分 EXECUTION/SUBAGENTS/SKILLS。
4. Agent 的聊天页嵌入终端与浏览器；独立浏览器共用同一个 BrowserViewModel；文件和仓库分别进入 CodeEditor 与 GitRepository。ChatScreen.kt:390、481–608 用内容剩余宽度 720dp 分流；宽屏内嵌不等于允许自动执行命令。TianXuanNavHost.kt:754–756 只把 TerminalRoute.project 传给 StandaloneTerminal，不能据此实现 toolId 自动执行。
5. 以 TianXuanWidthClass.kt 中的 600/840dp 为整窗断点；聊天会话栏还要扣除导航预留 240dp，再满足 240+8+360dp 的实际条件。ChatSessionsPane.kt 与 TianXuanPaneLayout.kt 保存用户拖拽值、限制显示宽度，狭窗回落抽屉。隐藏入口必须同时移出触摸、焦点和读屏树。
6. WorkflowEditorScreen、审批、模型选择、队列、分支、运行时间线、工具差异、附件和 PDF 预览是页面内部状态，不是额外的 Navigation 3 路由。旧界面能力仍须逐项迁移和联调，不能用路由数量推断覆盖率。
