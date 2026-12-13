# WebChat 切换项目时说明保存目标

[列表失配保护](WEBCHAT_WORKSPACE_TARGET.md)解决原文件不再匹配的问题。这里处理原文件**仍能匹配，但用户正在浏览另一项目**的情况。切换目录不丢草稿，不把编辑器自动改绑到浏览中的项目，也不发出自动保存请求。

## 复现

用真实 App 及合成目录依次打开 `/workspace/demo/notes.txt`、编辑、回到含 `demo` 和 `other` 的有效根列表、进入 `/workspace/other`。即使该目录也有 `notes.txt`，旧版编辑器仍指向原文件。基线 [8c6252d](https://github.com/xiaozhe7772222/tianxuan/blob/8c6252d/webchat/src/App.tsx#L620-L646) 与仅加入前一步失配保护的版本，在这一情形点击保存均不经确认就尝试 PUT 到原项目。此处没有发生目标失配，不能把正常跨项目浏览误判为原文件被删除。

## 行为

- [保存的上下文](src/App.tsx#L330-L342)只用最近成功根列表中已判可用的 `name`、`path` 两个字段。[项目比较](src/workspaceSelection.ts)用原路径和分隔符边界判断归属，名称仅用于提示。不会从客体路径反推登记名，不借此生成 API 路径或授予权限。没有经核对的名称时不猜测；不新增根查询。
- [文件区](src/components/ContextPane.tsx#L140-L166)在根列表显示仍指向哪个原项目；浏览另一项目时同时标明正在浏览的项目，并说明保存和下载仍指向原文件。仅回根列表、进入同项目子目录不增加跨项目弹窗。
- [手动保存](src/App.tsx#L649-L675)先检查目标、编辑版本、列表批次、大小和在途写入。已失配的目标仍然禁用，旧回调不能再发起确认或请求。针对另一项目时，弹窗只包含两个核实过的项目名和决定所需的提示，不附文件路径或草稿正文。取消不发 PUT；确认仅允许本次保存，沿用原文件路径，后续保存仍需重新决定。
- 如果上一次保存回执不明，把核对提示和跨项目提示合并为一次确认。切换到新文件继续使用原来的未保存修改保护：拒绝、失败时不改原文件与草稿；明确确认并成功打开另一文件后才切换编辑器。
- 用 `demo` 与 `demo副本` 验证前缀相近时不会误判为同一项目，另用两个同名文件验证未改写 PUT 正文和下载链接。下载只增加目标说明，不改变协议。没有新增网络、存储、权限或后端接口。

## 离线复验

在装有冻结依赖的 `webchat/` 目录下，Node 24.24.0、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test --test-name-pattern='workspace switch:' tests/taskEntry.test.ts tests/taskPanel.test.ts
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

同套测试放在仅有前一步失配保护的源码上，179/187 通过，8 项失败；修正后[入口](tests/taskEntry.test.ts#L2140)和[静态渲染](tests/taskPanel.test.ts#L385)新增聚焦 11/11、全量 187/187、0 跳过，两次类型检查通过。使用合成数据、模拟确认和内存请求，不证明真实目录仍然存在，也不是浏览器、Android 宿主、设备或 APK 实测。静态资源另步同步。
