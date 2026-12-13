# 只读预览：先核对当前目录，再提供文件选择

[集成审查](WEBCHAT_WORKSPACE_PREVIEW_INTEGRATION_AUDIT.md)发现，退出 A 后把 A 审核通过的条目继续传给 B，会在 B 的新面板中生成调用 A 读取方的按钮。本次只改默认关闭的独立预览组件，不接入 App。

## 处理规则

- 用户[显式进入](src/components/SafeWorkspacePreview.tsx#L59-L77)后，[固定一份行和读取函数的对应关系](src/components/SafeWorkspacePreview.tsx#L22-L31)，只用传入的元数据执行[现有子项核对](src/workspaceChildren.ts#L31-L59)。不获取读取能力、不重新列目录、不解析或改写路径。
- 空目录标识、顶层项目列表 `/workspace`，或任一原标为 `ready` 的行现在无法通过当前目录的整组核对（包括路径错位、重复），均不给控制器传入任何条目。面板告知无法核对列表，不展示旧行或正文，不冒充空目录，也不能复核或保存。
- 原本已拒绝的行不因这次核对而升级。没有上述整组矛盾时，合法同级行仍可正常选择。换成新的合法列表后，必须再次进入并点击文件。之前的选择回调及未完成结果仍失效。

**这不是授权校验。** 如果调用方为看似正确的 B 行配错了读取函数，或同一路径已换成其他对象，字符串核对无法识别。授权、当前文件身份、严格解码及回执有效性仍须由可信宿主保证。现有旧桥没有因此获得这些能力。未更改底层控制器和普通编辑器，没有自动读取、写入、重试或后台复核。

## 离线复验

在原锁依赖的 webchat 目录中使用 Node 24.24.0、React 19.2.4、TypeScript 5.9.2。原样重跑[集成审查中的临时副本命令](WEBCHAT_WORKSPACE_PREVIEW_INTEGRATION_AUDIT.md#复跑修正前的红测)，结果从 2 过 1 失败变为 3/3。下表仅统计切到 B 后的增量；均为合成数据，暂存均为 0。

| 给 B 的输入 | A 获取/打开 | B 获取/打开 | B 下的正文 |
| --- | --- | --- | --- |
| 原样沿用 A 的已通过行 | 0/0 | 0/0 | 无；修正前 A 为 1/1 并显示了 A |
| A 的行按 B 审核后已拒绝 | 0/0 | 0/0 | 无 |
| B 的合法同名行及读取方，手动点击 | 0/0 | 1/1 | 仅 B |

```sh
node --experimental-strip-types --test --test-name-pattern='^preview rows:' tests/taskPanel.test.ts
node --experimental-strip-types --test --test-name-pattern='^(safe preview|preview surface|preview access|preview recheck|preview rows):' tests/taskPanel.test.ts
node --experimental-strip-types --test tests/taskPanel.test.ts
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --jsx react-jsx --lib ES2022,DOM,DOM.Iterable --skipLibCheck src/App.tsx src/components/SafeWorkspacePreview.tsx tests/support/previewHost.ts
```

[新增 5 项](tests/taskPanel.test.ts#L1669-L1790)先在 #22H 源码上验证为 1 过 4 失败，修正后 5/5。覆盖旧数组及其副本、混合与重复列表、同名 B 先完成而 A 迟到、原拒绝行不升级、空标识及根列表。预览组合 27/27，面板文件 77/77，严格类型检查通过。普通 App 仍只显式传入原有 17 个面板参数，36 组默认静态输出摘要不变。

仅核验内存事件、实际组件方法和静态渲染。没有真实用户文件、浏览器、服务、设备、Vite 构建或 APK 验证。
