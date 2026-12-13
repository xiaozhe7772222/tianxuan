# WebChat 子条目：核对当前目录、名称与原始路径

[dbcc5c8](https://github.com/xiaozhe7772222/tianxuan/blob/dbcc5c8/webchat/src/App.tsx#L316-L335) 已有[根项目防误选](WEBCHAT_WORKSPACE_ROOTS.md)，但非根目录仍信任返回的路径，[点击后原样打开](https://github.com/xiaozhe7772222/tianxuan/blob/dbcc5c8/webchat/src/App.tsx#L845-L851)。问题在于客户端选中的字符串和宿主最终解析的对象可能不同。这一步只改浏览器和离线测试，沿用 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 宿主。

## 核对路径在各层的含义

1. [WorkspaceFileService.kt 52–65](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L52-L65) 逐个返回直接子条目，名称来自 `file.name`，相对路径相对登记根计算。[WebChatBridgeServer.kt 440–455](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L440-L455) 返回当前目录的逻辑 `path`，每项带 `name`、`path`、`isDirectory`、`size`。
2. [api.ts 24–44](src/api.ts#L24-L44) 用 URL 查询参数发送目录、文件读取，用 JSON 发送保存；[下载链接](src/api.ts#L63-L65)用编码后的路径。[AndroidHttpServer.kt 190–207](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L190-L207) 保留原查询字符串，[WebChatBridgeServer.kt 581–585](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L581-L585) 对参数值作一次 UTF-8 URL 解码。不能再把文件名里的字面 `%2F` 当作斜杠。
3. [目录、读、写、下载](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L440-L484) 均先调用[路径解析器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L540-L556)，替换反斜杠，去整个路径首尾空白和末尾斜杠，再按首段取项目名。[文件服务 139–158](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L139-L158) 说明空格可以是文件名的一部分，并单独核对登记目录和规范路径。不同处理器对共享根和下载的条件仍不相同。

以下是合成目录 `/workspace/demo`，`␠` 表示一个真实的 ASCII 空格。旧 App 与真实 api.ts 在内存模拟收发条件下，GET、下载链接解码和 PUT 均保留名称。中列是按宿主源码对这些具体字符串作的离线对照，不是 Android 执行记录。

| 点击行名称 | 旧路径经宿主规则处理后的相对部分 | 现在 |
| --- | --- | --- |
| `notes.txt␠` | `notes.txt`，可能是另一个文件 | 解释末尾空白并禁用；无尾空格的同级项仍可选 |
| `docs\notes.txt`（单个名称） | `docs/notes.txt`，变成多级路径 | 解释反斜杠并禁用；先进入真正的 docs 再点文件不受影响 |
| `合法␠+%2F.txt` | `合法␠+%2F.txt` | 三种传递方式均保留原值 |

## 客户端处理

- [App](src/App.tsx#L309-L342) 要求本次响应的 `path` 逐字等于请求目录，`items` 必须是数组。子目录异常或最新请求失败时不采纳回包路径，撤下旧条目，显示可刷新提示，保留当前目录和编辑器。过期响应不能覆盖新列表。
- [子项判别](src/workspaceChildren.ts) 只接受字符串名称和路径、布尔目录标志，且同一列表中的名称与路径各自唯一。路径必须以当前目录加分隔符开头，剩余内容是与名称逐字相同的单段。不接受空名、点段、斜杠、反斜杠、控制字符、孤立代理单元或尾部空白。后两类的预检是客户端保守限制，不代表宿主会拒绝所有这些输入。有限非负数 `size` 仅用于显示，不作授权或大小门槛。
- [界面](src/components/ContextPane.tsx#L114-L136) 对不确定条目给出原因，不显示另一个目标路径，不生成对应下载入口。[点击](src/App.tsx#L850-L855) 复核当前批次、原行对象及本地判定，拒绝已替换行、复制行和伪造状态。不可用条目不会发起目录或文件请求，也不会弹出丢弃草稿提示。可用条目仍发送响应中的原值，不拼出替代请求、不猜测登记名。
- 标签、路径按钮与编辑器标题保留首部和连续空格，仍单行截断。区分组合与分解 Unicode；不改大小写、百分号、加号或合法共享子路径。共享起始目录仅用于隔离测试，不新增共享访问入口，也不推断下载权限。

## 离线复验

在已有冻结依赖的 `webchat/` 目录（Node 24.24.0、TypeScript 5.9.2）：

```sh
node --experimental-strip-types --test --test-name-pattern='workspace children:' tests/taskEntry.test.ts tests/taskPanel.test.ts
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

先将旧夹具中凭空构造的点击改成来自已列出的实际行，dbcc5c8 生产源码仍为 149/149。加入 14 项后，旧源码 151/163、12 项失败；两项原本就通过的对照为原值传输和过期响应。修正后聚焦 14/14、全量 163/163、0 跳过，两次类型检查通过。

[入口测试](tests/taskEntry.test.ts#L1589) 遍历固定前缀后每一种单 UTF-16 单元后缀，使用独立数值范围逐项比对：63402 个通过、28 个尾空白、1 个反斜杠、2105 个其他不可用，共 65536 个。另以 9 个完整安全名称检查 GET、下载链接和 PUT 原值；[静态渲染](tests/taskPanel.test.ts#L310)核对禁用、提示和空格样式。这里的穷举仅限一个后缀位置，不代表所有文件名、Unicode 版本或设备都已验证。

没有读取真实工作区文件、启动宿主、访问网络、加权限或改变文件保存协议。不验证文件存在、符号链接、登记变化、并发外部修改或实际 APK。资源另步同步。
