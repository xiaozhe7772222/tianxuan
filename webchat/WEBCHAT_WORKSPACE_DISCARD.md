# WebChat 原目标刚失配时，撤回之前的丢弃决定

[原目标失配保护](WEBCHAT_WORKSPACE_TARGET.md)会暂停后续保存，并防止已失效的待打开条目覆盖旧草稿。还存在相反的顺序：**待打开条目仍能匹配，但原文件刚刚无法核对**。本步只调整该时序的客户端决定，不改宿主、协议、权限或其他确认规则。

## 复现与边界

以前一版[选择保护资源](WEBCHAT_WORKSPACE_SELECTION_ASSETS.md)对应的 App 为基线，旧 `src/App.tsx` SHA-256：`15741523410edd41f1164662f814e79e7230bea613b6b8379cbe28d693aaceba`。

1. 在合成目录中打开 `notes.txt`，写入尚未保存的修改。用户确认切换至 `other.txt`，第二个 GET 尚未返回。
2. 通过现有 `workspace_changed` 路径触发的刷新成功，列表只剩 `other.txt`。前一步保护已显示原文件无法核对；此时编辑器仍有未保存修改。
3. 原版随后收到 `other.txt` 的有效内容时，仍使用失配前的决定清掉原草稿并切换。两次 GET、一次确认、没有 PUT。修正后同样顺序下仍保留原文件、草稿、失配保护和重新选择提示。

[变更点](src/App.tsx#L317-L335)只在当前编辑器**首次**确认失配、已有未保存修改且另一读取仍在途时撤销该读取对编辑器的更新资格。没有撤回已发出的网络请求。迟到的成功、空字符串、无效内容或失败均不能再替换原稿或错误提示。同名重现不能恢复旧决定。用户可重新选择，拒绝时不发请求，确认且成功后才能切换；后续相同失配不会让一次新的明确决定陷入循环。

没有未保存修改时不额外阻止有效切换。过期或失败的刷新、仍与原目标匹配的列表不是失配证据。新文件自身不可核对时，仍由已有保护拦截。没有自动读取其他文件或保存、重试、复制到剪贴板、创建持久草稿。

## 离线核验

在具备冻结依赖的 `webchat/`，Node 24.24.0、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test --test-name-pattern='workspace discard:' tests/taskEntry.test.ts
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

同一测试集在旧生产源码 189/192，3 项失败；修正后[聚焦](tests/taskEntry.test.ts#L2333) 5/5、全量 192/192，0 跳过，两次类型检查通过。真实 App 逻辑使用模拟 hooks、内存请求和合成数据；没有接入真实工作区、Flutter 宿主、平板或 APK。内置资源另步同步。
