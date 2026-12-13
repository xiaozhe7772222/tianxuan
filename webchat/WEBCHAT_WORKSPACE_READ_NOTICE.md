# 在途文件读取收到同路径通知时保留编辑器

修复[版本审阅](WEBCHAT_WORKSPACE_VERSION_AUDIT.md)的第一个反例：A 有修改，用户确认尝试切换至 B。若 B 的文件 GET 尚未返回时收到精确 B 路径的变更通知，不能再用那次回复丢弃 A 的草稿，即使目录仍有同名同大小的 B。

[App.tsx:620–644](src/App.tsx#L620-L644) 为每一次手动读取单独创建标记；[工作区事件处理](src/App.tsx#L711-L720)仅在当前标记与通知路径字符串完全相等时令这次结果失效。没有裁剪、解码、补齐、推算项目归属或按前缀匹配。变更通知只说明该次读取可能过期，不判断哪一份更新、由谁写入或文件已删除。

- 仍按既有逻辑刷新目录。没有额外文件 GET、PUT、自动重试、重新确认弹窗或扩大权限。已发出的请求并没有被撤销；其迟到的成功、空正文、无效载荷和错误都不再改动编辑器。
- 仍可手动重新选择。新请求使用独立标记；有旧稿时仍需新一轮切换确认。旧回复不能取消、覆盖或替新请求做决定。首次打开被打断时也会请用户重新选择。
- 仅处理客户端已经观察到的通知。没有收到通知、断线、有外部写入但旧桥没有发事件，均没有建立版本保证。未改 HTTP 缓存、宿主返回头或写入接口。首次覆盖前的提醒和内置资源另步处理。

## 本地红绿复核

在有冻结依赖的 webchat 目录（Node 24.24.0、TypeScript 5.9.2）：

```sh
node --experimental-strip-types --test --test-name-pattern='^workspace read notice:' tests/taskEntry.test.ts
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
```

[7 项聚焦用例](tests/taskEntry.test.ts#L2582)：目标通知早于回复或目录、首次打开、重复通知、同路径再次选择与旧请求先后返回、相似/异常路径、已被取代的旧选择、列表失败或无效、同一文件重开。相同测试集在旧源码为 203/208（5 项失败，2 项新增对照通过），修正后聚焦 7/7、全量 208/208，零跳过，两项类型检查通过。历史五项反例的第一项与两个对照通过，仍留下两项首次覆盖问题。均为真实 App 代码与合成 hooks/内存接口，不涉及真实工作区或设备。
