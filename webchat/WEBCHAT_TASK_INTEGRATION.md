# WebChat：把任务筛选接入 React

基线：[v0.46.0 的 App.tsx](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/src/App.tsx#L519-L554) 和 [检查点 1](https://github.com/xiaozhe7772222/tianxuan/commit/ed48adc)。
这次修改的是保留的 `webchat/` 源码。先前的[独立函数检查](TASK_EVENT_GATE.md)和[静态资源对照](WEBCHAT_BUILD_PROOF.md)记录的是接入之前的结果。本次没有改 Android、APK 内置资源、服务端协议或依赖清单。

## 接入后的行为

- [useRealtime](src/hooks/useRealtime.ts) 将 `chat_task_event` 的原始文本单独交给[门禁函数](src/taskEventGate.ts)。这样可以发现重复的顶层字段。其他事件沿用原有回调。
- [App](src/App.tsx) 在发起运行请求前保存会话和任务两个标识。[状态存储](src/taskUiState.ts) 每个会话只保留一个当前任务。后台会话结束时只移除它自己的任务，不能清空正在查看的会话。未知任务、旧任务和格式错误的通知不会建立新任务。
- `waiting_approval` 隐藏运行和取消控件，保留原任务标识。只在对应会话可见时向原有待审批列表接口重新读取，不从 SSE 数组直接生成审批按钮。切换会话、换任务、完成审批或收到终态后，迟到的读取结果不能覆盖当前列表。
- 与 [Android 生产端](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L338-L363) 对齐：`completed` 和 `error` 均结束对应任务的运行显示并清理该会话的可见审批卡，不新增“执行成功”提示。未把 `cancelled` 当作本版新事件。渲染用 `turnId` 不替代 `taskId`。
- 延迟到达的发送回执、审批响应或取消回执不能恢复旧任务或终止新任务。发送期间切换会话，旧会话的忙碌标志不会禁用新会话，也不会因旧回执而清空新会话输入。

## 离线复核

使用既有锁文件和已缓存依赖，Linux、Node 24.24.0、pnpm 10.28.0、TypeScript 5.9.2、Vite 7.1.7。未接触真实服务器、账号、配对码或设备。

| 检查 | 结果 |
| --- | --- |
| 负对照：完整原版源码，仅加入 `tests/taskEntry.test.ts` | 4 项均在对应断言处失败。分别是错误清理任务、未刷新待审批列表、切换会话保留旧运行标志、审批响应恢复已结束任务。 |
| 入口回调检查 | 初次接线仍有 1 项失败：切换会话时沿用了全局发送中状态。限定到发起会话后，4 项全部通过。 |
| 全部测试 | 24 项通过，0 失败、0 跳过。原有 4 项、门禁 8 项、状态 8 项、入口回调 4 项。 |
| 类型检查与构建 | `pnpm typecheck` 及 `pnpm build` 通过，Vite 转换 42 个模块。连续两次最终构建的 3 个文件路径和摘要一致。 |

[入口回调测试](tests/taskEntry.test.ts) 用已有 TypeScript 编译器转译实际 App 和 hook，在合成 Hook 状态、EventSource 与 API 回调中执行；不是浏览器或 React DOM 测试。[状态测试](tests/taskUiState.test.ts) 单独核对异步回执、等待和终态的先后次序。
从包含此提交的 `webchat/` 目录运行。冷缓存需先准备原锁文件依赖，入口回调测试需要已安装的 TypeScript。

```sh
corepack pnpm install --offline --frozen-lockfile --ignore-scripts
corepack pnpm test
corepack pnpm typecheck
corepack pnpm build
(cd dist && sha256sum index.html assets/*)
```

复查负对照时，在独立的 v0.46.0 副本中只加入入口测试文件，使用相同的缓存依赖，运行 `node --experimental-strip-types --test tests/taskEntry.test.ts`。不要把预期失败的基线混入当前版本的通过数量。

| 构建产物 | 字节数 | SHA-256 |
| --- | ---: | --- |
| `index.html` | 742 | `2808fd6396da6f7de95daddc3223ef3b877d04579176dfc1cf77ca4145bd3a67` |
| `assets/index-DeXg45G9.js` | 233697 | `34735e15fb075d07016d3becd2e10092cd99601317505c05f4d0c73e6e127ab3` |
| `assets/index-Y1f61e-E.css` | 33313 | `9c3d8fc54e1362ab7b7bd476b4b249a4221405368c13788e211269fefb12169d` |

HTML 各引用一个实际存在的 JS 和 CSS。新脚本包含 `refresh_approvals` 与 `reconcile_run` 分支，原脚本均无；CSS 与原版逐字节一致。

## 仍需单独验收

这个客户端只跟踪本页面知道的运行，不会从未知的广播推定任务归属。重新打开页面仍可按会话读取待审批列表。本版通知没有同一任务内的顺序号，无法仅靠会话和任务标识识别所有同任务重放。审批最终仍由宿主核对。

这次没有把 `dist/` 复制进 `app/src/main/assets/webchat/`。打包时需要同步相同构建的 HTML、JS 和 CSS，核对 APK 内路径与摘要，再验证真实浏览器、并发会话和 Android 平板。
