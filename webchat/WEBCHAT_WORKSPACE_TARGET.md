# WebChat 已开文件：列表不再匹配时暂停保存与下载

[8c6252d 的条目保护](WEBCHAT_WORKSPACE_CHILDREN.md)会阻止点错新条目，不能撤销先前已打开的编辑器。这里单独处理**已开文件或待读取文件与最新有效列表不再相符**的情况。没有新增取证请求，也不把一次失败或一个事件当作文件已删除的证明。

## 旧行为和风险

离线运行 [8c6252d App](https://github.com/xiaozhe7772222/tianxuan/blob/8c6252d/webchat/src/App.tsx#L620-L646)，在合成 `/workspace/demo` 中打开并修改 `notes.txt`，分别用当前保存按钮和列表变化前捕获的保存回调测试。下列四例旧版均发送 `PUT /workspaces/file`，正文仍指向 `/workspace/demo/notes.txt`，无确认。修正后两种回调都不发，文本和未保存标志不丢失。

| 最新成功列表 | 列表与编辑器的冲突 |
| --- | --- |
| 根列表中 `demo` 的路径变成 `/workspace/renamed` | 同名行已被判为别名，不能证明是原项目 |
| 根列表只剩 `other` | 找不到原项目对应的可选目录 |
| `/workspace/demo` 返回空数组 | 找不到原文件 |
| `notes.txt` 变为目录 | 名称相同但条目类型不同 |

[v0.46.0 写处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L464-L470)解析路径后调用[文件服务](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L76-L90)，按[当前登记和路径边界](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L122-L158)解析，允许目标尚不存在，目录则拒绝。因此旧路径可能解析到新登记位置、重建文件或被拒绝。这里实证的是旧客户端仍尝试写入，不是已经覆盖真实文件。

## 本页如何处理

- [判别函数](src/workspaceSelection.ts)只核对当前一级。目录必须是原文件的严格祖先，含分隔符边界；根及中间层要求同一路径的可选目录，末层要求同一路径的可选文件。缺失、重复、类型变化或已判不可选均不能继续依赖旧绑定。兄弟目录、近似前缀、文件大小变化不作失配处理。
- [App](src/App.tsx#L312-L361)只采用最新、请求路径与回包路径相符且条目为数组的成功列表。列表加载失败、回包格式错误、过期响应不产生这种否定。原有 `workspace_changed` 只触发列表刷新；宿主也会在本页写后广播它，事件没有作者或版本，不能据此认定他人改动。
- [编辑器](src/components/ContextPane.tsx#L96-L161)撤下本页下载入口、禁用保存并说明先保留修改；内容仍可编辑。旧保存回调失效，旧输入回调也不能抹掉失配标记。相同路径重现不会解锁。用户须从可选列表主动打开文件；未保存内容仍需先确认丢弃，拒绝、失败或无效读取保留原稿。仅成功读取字符串内容建立一次新的打开记录。
- 等待中的读取若被新列表否定，即便同名条目后来恢复，迟到内容也不会覆盖编辑器。若否定的是准备切换到的文件而非当前文件，仍保留当前文件原有可用性。
- 不能撤回已发出的 PUT。若发现失配后才收到 `saved: true`，只提示收到回执，不把当前草稿标为已保存；先收到回执后发现失配也不继续展示旧的成功提示。丢失、非布尔或否定回执保留待确认状态，不能通过“再次保存”绕开保护。没有自动 PUT。

仅切到另一个项目、原项目仍匹配的情况另行处理。未实现服务器端版本、同名同路径替换检测、原子条件写、已发请求撤销或旧下载地址撤销。保留的是当前页面内存中的文本，不是持久备份。

## 离线核验

在 `webchat/` 使用冻结依赖，Node 24.24.0 和 TypeScript 5.9.2：

```sh
node --experimental-strip-types --test --test-name-pattern='workspace target:' tests/taskEntry.test.ts tests/taskPanel.test.ts
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

相同测试在 8c6252d 生产源码为 165/176，11 项失败。修正后新增聚焦 13/13、全量 176/176，0 跳过，两次类型检查通过。[App 入口](tests/taskEntry.test.ts#L1887)使用模拟 hooks 和内存列表、回执；[界面](tests/taskPanel.test.ts#L360)使用 React 静态渲染。未连接宿主、设备或真实工作区，未验证 APK；静态资源另步同步。
