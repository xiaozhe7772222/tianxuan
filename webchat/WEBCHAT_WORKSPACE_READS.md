# WebChat：打开文件不覆盖更新的选择和草稿

基于 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 与 [e416b6c 编辑器](WEBCHAT_WORKSPACE_BUDGET_ASSETS.md)。本步保护原有读取和手动切换，不新增请求类型或宿主接口。

## 问题与判据

- [原文件读取](https://github.com/xiaozhe7772222/tianxuan/blob/e416b6c/webchat/src/App.tsx#L526-L537)在任意 GET 完成后都改动路径、正文和未保存标记；缺失内容还会被转换为空字符串。合成反例：先打开 A 再打开 B，B 先到而 A 后到，最终显示 A；已有编辑时打开另一文件，空对象回执会把编辑器置空并清掉未保存标记。
- [原目录读取](https://github.com/xiaozhe7772222/tianxuan/blob/e416b6c/webchat/src/App.tsx#L291-L302)也按返回先后更新。旧请求晚到会冲掉新的目录选择；背景工作区事件还可能在前台导航途中请求旧目录。
- [原生目录接口](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L421-L455)返回 `path` 和 `items`。[文件 GET](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L457-L462)只返回字符串 `content`，没有路径回显、版本号或写入凭据。不能把缺字段当空文件，也不能从响应中推断文件身份。

## 新的处理

1. [页面](src/App.tsx)以一次打开的本地对象区分同路径重开；每次编辑生成新的本地修订。打开别的文件或重开当前文件时，若现有内容未保存，先明确问是否放弃。拒绝时不发文件 GET。确认只允许这一次成功的切换，不提前删稿。
2. 仅当前仍有效的文件读取可以替换编辑器。用户再次选择、继续输入、保存或手动进入目录都会让旧读取失效。即使同路径重新打开，旧文本框回调也不能改动新文件。已确认切换后继续编辑，旧决定不再覆盖新稿。
3. 空字符串是合法空文件。缺失、null、非字符串或读取异常均保留路径、正文、容量预检与未保存标记，在[工作区本身](src/components/ContextPane.tsx)内提示。过期响应或过期异常不显示。失败时不自动刷新、重试、清空或写入。
4. 手动选择目录优先于后台刷新。正在进行前台导航时，不让旧目录的背景事件抢占；多个后台刷新按最新一次选择应用结果。失效只指不再采用旧结果，不声称已中断网络传输。
5. 因编辑器改为不可变修订，保存回调也核对当前修订，避免覆盖新内容。该步骤不把保存回执改造成宿主版本证明；同一修订的多次提交和严格检查 `saved` 另行处理。

## 离线复核

在保留冻结依赖的 `webchat/` 使用 Node 24.24.0、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

将同一份[入口合成用例](tests/taskEntry.test.ts)和[面板测试](tests/taskPanel.test.ts)先放在 e416b6c 原生产代码上。129 项中原有 120 项通过，新增 9 项失败。修复后 129/129 通过，0 失败、0 跳过，工程和契约类型检查通过。覆盖文件乱序成功及错误、确认/取消、重开、无效或空正文、读取期间编辑、旧文本框事件、目录乱序、前后台优先级、连续刷新和编辑器内错误提示。确认框、传输和文件均为模拟数据，未读取用户文件。

工作区身份、路径转换、目录项结构和授权仍属于宿主边界，见[原有对照](WORKSPACE_BOUNDARY_FIXTURES.md)。本地修订不跨页面刷新，不是文件版本锁或服务器幂等键。通用 API、原[容量预检](WEBCHAT_WORKSPACE_BUDGET.md)、Android 资源和宿主未改，未对真实浏览器、APK 或设备做验收。
