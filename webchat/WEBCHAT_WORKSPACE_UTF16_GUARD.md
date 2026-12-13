# 工作区保存前：保留未配对 UTF-16 草稿，不发送 PUT

[原始解析与写码复核](WEBCHAT_WORKSPACE_UTF16_PROBE.md)表明，容量合格、JSON 解码成功，都不能保证未配对的 UTF-16 单元能原样写回。这里只收紧 WebChat 工作区文件更新的正文检查，不改宿主、协议、依赖、全局 JSON 序列化或聊天发送。

## 用户能看到的变化

- 草稿有不完整的字符时，仍可继续编辑。保存按钮暂停使用，提示第一个异常位置、可能变成问号的风险和重新输入后手动保存的方法。位置按从 1 开始的 UTF-16 单元计，不是字节、字素或行列号。提示不回显异常内容、文件名或路径。
- 同时超限、无法计量或有前次回执待核对时，仍保留相应的提示；不能把编码问题误报成请求体过大。改好字符只会恢复资格判断，之前的超限、失配、跨项目或待核对规则不变。
- 不替换、不删字、不同步到别处，不自动重试。草稿只保留在当前编辑器内，不能据此保证刷新页面或关闭应用后仍在。

## 代码边界

[workspaceWrite.ts](src/workspaceWrite.ts#L6-L36)用 Unicode 模式 `/\p{Cs}/u` 查找未配对的单元，记录首个零基偏移或 null。合法代理对是一个 Unicode 标量，不匹配该类别。保持 `path,content,append:false`、完整 JSON 2,097,152 字节和正文 4,194,304 个 UTF-16 单元的独立计量，原始正文不变。

[ContextPane.tsx](src/components/ContextPane.tsx#L39-L68)通过现有状态区和 aria-describedby 提示原因。[App.tsx:655–671](src/App.tsx#L655-L671)本来就会在确认框和 PUT 前检查当前编辑器、列表、保存状态与 `usage.allowed`，所以直接触发保存回调也无法绕过；此文件和 [api.ts](src/api.ts) 均未改动。仅覆盖这一客户端的主动保存，不是服务端防护，不能还原已损坏的字节，也不保证端到端版本一致。

## 同一测试集先红后绿

在带冻结依赖的 webchat 目录离线执行，Node 24.24.0、TypeScript 5.9.2：

```sh
node --experimental-strip-types --test --test-name-pattern='^workspace UTF-16:' tests/taskEntry.test.ts tests/taskPanel.test.ts
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

- 旧 #18B 生产源码：192/201，新增九项均未通过（包含旧逻辑仍发起模拟 PUT、缺少配对位置字段、错误归因等不同断言，不是九个独立事故）。修正后聚焦 9/9，全量 201/201，0 跳过，两个类型检查均通过。
- [App 边界 7 项](tests/taskEntry.test.ts#L2434)：逐一遍历 2,048 个孤立单元，直接调用保存也没有额外请求或确认；按 2,048 个码点一批覆盖全部 1,112,064 个合法标量，保留原字节计量。另验首个异常位置、反序、内嵌与跨界配对、修正后的旧回调、正好满额和多一字节、测量失败、上次回执、独立聊天。
- [原有线格式用例](tests/taskEntry.test.ts#L1006)不再要求单独 D800 获准写出，改用合法代理对、字面反斜杠文本、真正 U+FFFD 和问号验证线上封套。孤立单元的转义开销仍按六字节逐个核验，未对容量放宽要求。
- [React 静态界面 2 项](tests/taskPanel.test.ts#L411)：核对可编辑状态、按钮/说明关联、位置显示、编码和大小提示共存、前次待核对消息及修正后的正常状态。

以上均为模拟 hooks、内存请求及 React 静态渲染，没有调用真实服务、设备或工作区。Android 静态资源单独同步。
