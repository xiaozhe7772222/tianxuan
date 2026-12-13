# 重放 0.1.5 组包前输入记录

只读核对 `dcd02aa81b62c27e18b6c8481f6bd4b52a484100`（0.1.5+6）与洁净副本的 125 个 Git 文件。无需安装依赖、编译、签名或连接平板。[0.1.4 的入口和规则](../preview-inputs/README.zh-CN.md)不变；这里只复用它的树路径解析、文件/执行位检查、版本行和 Git blob 比对。本入口不接受别的版本或覆盖参数。

```sh
node --test rewrite/tests/preview-inputs/verify-inputs.test.mjs rewrite/tests/preview-inputs-015/verify.test.mjs
node rewrite/tests/preview-inputs-015/verify.mjs --repo "$LOCAL_REPO" --source "$CLEAN_015"
```

在仓库根目录使用 Node 24 和支持 `--no-lazy-fetch` 的 Git；只用可信本地副本，缺对象即阻塞，不下载。源目录只能含 tablet_app、flutter/tianxuan_flutter_ui、rust/agent-core 和 rust/android-bridge，保留 Git 记录的执行位，不含 .git、生成文件、链接、APK 或凭据。检查期间不应有其他写者。

- 对照 0.1.4 与 0.1.5 两份 NUL 分隔的 Git 树记录及其固定摘要。68 个 UI 文件与 `46e338dd21976bee1b270bd7c69d202c9e6a2440` 双向相同；应用 lib、test、diagnostics 仍与 `b124a5e4edc4087cf4c309ad48b5c3b2664bdcaa` 一致。只允许 UI 5 改 11 增、应用版本行和一份新说明。Android、两份 Rust 源及所有锁文件不变。
- 成功退出 0 的单行 JSON 必须与 [0.1.5 输入记录](../../build-evidence/ide-preview-dcd02aa/input-check.json)逐字节一致（SHA-256 `7505c8a86376fb8a9c3cbd02df612f5fc417da5f71dcc80ddefe2fdc6800ed80`）。失败退出 1，不在错误中输出私人路径。三项 false 只标明本门自身未运行测试、打包或验设备；实际构建另看[成品回执](../../build-evidence/ide-preview-dcd02aa/README.zh-CN.md)。
- 本次禁网复验：原 14 项和新增 10 项均通过。新增测试以两份固定源码清单的摘要模拟对象相等性，逐一拒绝缺失的 16 项变更、68 项 UI 漂移及受保护路径改动；真实 Git 身份另在命令行复验。洁净 0.1.5 输出与回执一致；洁净 0.1.4 目录和已生成 AOT 的 0.1.5 目录都被拒绝。
