# WebChat：停止回执不代表任务已经停止

基准为 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)、保留的 [0ae073c 页面](WEBCHAT_RECONNECT_ASSETS.md) 与 [f36b63a 审计](TASK_RECOVERY_CONTRACT.md)。这是第一项客户端修复，只涉及用户主动点击“停止”的路径。

## 为什么不能在 2xx 时直接撤下运行

[原版任务路由](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L367-L381) 先按网页任务号移除内存映射，命中后通过[网关](../app/src/main/java/top/wkbin/tianxuan/webchat/TianXuanWebChatAgentGateway.kt#L95)发起[异步会话取消](../harness/src/main/java/top/wkbin/tianxuan/harness/HarnessLoop.kt#L742-L792)。`cancelled:true` 只说明有对应映射并发起了请求，`false` 表示没找到映射。两者都可能是 200。旧 [App:495–505](https://github.com/xiaozhe7772222/tianxuan/blob/0ae073cbedc6f8612c1a3a9def4b096d4498188e/webchat/src/App.tsx#L495-L505) 没有读取这个布尔值，成功返回后便尝试移除本地运行。旧回调还可能在界面重绘前连续发出两次请求。

## 变更与范围

- [App](src/App.tsx) 在请求前先对当前运行锁定操作，再用原始网页任务号发一次原有 POST。没有增加探测、轮询或重试，也没有改变宿主取消范围。
- [任务存储](src/taskUiState.ts) 以当前运行对象身份防止过时回执覆盖终态或下一轮。保留会话、任务号和首次进入待确认的本地时间，撤下执行控件，令旧审批读取失效。发生断线后不再使用断线前的回执更新分类。
- [面板](src/components/ChatPanel.tsx) 区分已请求停止、未找到对应网页登记和结果未知。请求未回、非布尔响应、空响应、异常均为未知，不显示已停止或已完成。当前会话可编辑草稿，不能再发消息、停止或审批；聊天记录不由本路径移除，其他会话不受影响。
- 等待审批提示不是停止结果。停止未核实期间不凭这一提示重新开放审批。原有精确匹配的 `completed`、`error` 仍撤下本地运行，不将其解释为持久任务或工具成功。只有普通 SSE 失联、没有不确定写入时，原有等待恢复规则不变。

## 离线复核

在保留冻结依赖的 `webchat/` 目录，使用 Node 24.24.0 及 TypeScript 5.9.2：

```sh
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

先只把[入口测试](tests/taskEntry.test.ts)和[面板测试](tests/taskPanel.test.ts)放到旧源码副本。92 项中原有 84 项通过、新增 8 项全部失败；包含捕获旧回调连点时实际记录两次取消 POST 的合成反例。再修改上述 3 个生产文件，92/92 通过，0 失败、0 跳过，工程和夹具类型检查均通过。覆盖两个布尔值、缺失或错误类型、异常、旧回调、停止期间的等待提示、终态及新运行优先、再次失联、跨会话导航和面板文案。

合成入口使用真实 App 与 hook 回调，连接、请求及状态更新由测试替身提供；面板由 React 服务端渲染检查。此步未改宿主、构建依赖、权限或 Android 资源，不是浏览器、APK 或平板验收。若没有后续精确匹配提示，仍需在天玄应用内核对；真实持久任务读取仍未实现。
