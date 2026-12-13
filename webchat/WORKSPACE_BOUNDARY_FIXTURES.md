# WebChat 工作区身份与容量：离线契约夹具

**这是对照测试，不是接入或授权。** [发行基线 v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 与[已冻结的 WebChat 版本](https://github.com/xiaozhe7772222/tianxuan/tree/0ae073cbedc6f8612c1a3a9def4b096d4498188e)在下述入口使用相同的路径语义、请求字段和容量单位。延续[运行边界记录](JS_RUNTIME_BOUNDARIES.md)，本次只在测试目录增加[纯 TS 夹具](tests/contracts/workspaceBoundary.ts)和[合成用例](tests/workspaceBoundary.test.ts)。未改生产源文件、工作流、依赖、Android 资源和原生代码。

## 身份：登记名、客体路径、网页路径各有用途

1. [WorkspaceManager.kt:198–242、546–560、920–939](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L198-L242) 分开记录工程名、宿主目录和客体路径。自定义目录、嵌套目录、共享存储都可能打破“登记名等于第一段目录”的假设。登记名以 Kotlin `Char` 检查首字符和后续字符，上限 64 个 UTF-16 单元；共享空间名称 `sdcard` 不作为普通工程接纳。
2. [WebChatBridgeServer.kt:421–455](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L421-L455) 根列表返回 `name = project.name`、`path = project.linuxPath`、`isDirectory = true`、`size = project.sizeBytes`。子目录返回 `name`、按登记名和相对路径重组的 `path`、`isDirectory`、`size`。大小不证明项目身份，宿主物理目录不在此接口中。
3. [App.tsx:376–385、740–743](src/App.tsx#L376-L385) 新会话取 `/workspace/` 后首段，列表项点击使用返回的 `item.path`。原版对应 [App.tsx:344–352](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/src/App.tsx#L344-L352)。[桥:540–556](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L540-L556) 将路径解释成登记名和相对部分；[会话:265–271](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L265-L271) 对不符合条件的值使用空工作区，不能将其视为项目已绑定。
4. [文件服务:122–158](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L122-L158) 在宿主处理登记、共享空间和规范化目录检查；[下载:472–484](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L472-L484) 有独立检查。不能把客体目录、WebChat 项目名、宿主目录或原生 [SessionConfig.workingDirectory](../runtime/src/main/java/top/wkbin/tianxuan/runtime/shell/LinuxSession.kt#L16-L25) 相互替换。桥[注册的路由](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L88-L94)没有直接的通用终端或任意网络操作接口。

夹具只比较三份**独立输入**：合成登记记录 `{name, linuxPath}`、合成根列表项 `{name, path, isDirectory}` 和所选逻辑路径。登记记录不是新增的线上 API。示例：登记名 `alias` 的客体目录是 `/workspace/demo`，同时存在登记名 `demo`、客体目录为 `/workspace/other` 的工程。此时不论传回原路径还是把首段重写为 `alias`，都只能得到 `alias_mismatch`；不选择另一项目，不生成替代路径。

| 对照结果 | 含义 |
| --- | --- |
| `invalid_root` / `unregistered` / `ambiguous_registration` / `changed_registration` | 根项无效、无独立登记、名称重复或所选路径落在多个登记之内、当前记录与列表不一致 |
| `guest_path_only` / `nested_root` / `alias_mismatch` | 非标准 WebChat 项目根、多层工程根、登记名与目录段不一致 |
| `unstable_path` / `different_root` / `relative_file_required` | 字符串会被归一化或不稳定、越出精确目录段边界、文件操作缺相对路径 |
| `unsupported_operation` / `consistent` | 非本夹具覆盖的操作；或仅在本次比较中一致 |

这是保守子集，不照搬服务端的自动裁剪或分隔符替换。路径已是逻辑字符串，不再解码百分号，不做 Unicode 归一化。内部空格和合法名称要保留。只检查合成的、类型已知的输入，不把它当任意 JSON 的运行时解码器。即便 `consistent`，也无法证明实际登记世代、文件类型、符号链接、设备权限、客体挂载或内容未变化；这些仍由宿主验证。

## 容量：同一个数字不是同一个限制

| 对象 | 比较量与闭区间上限 | 证据 |
| --- | --- | --- |
| 单次进程输出捕获 | stdout、stderr **各**保留前 2,097,152 字节；不是合计，不是交互式 PTY 的协议上限。末尾可另加截断说明 | [ProcessShellExecutor.kt:42–47、124–171、190](../runtime/src/main/java/top/wkbin/tianxuan/runtime/shell/ProcessShellExecutor.kt#L124-L171) |
| 请求行或任一首部行 | 每行 8,192 字节，按有效 ASCII 线格式计，不含 CRLF。文件 GET 路径以 URLSearchParams 编码后的请求行计算 | [AndroidHttpServer.kt:239–258](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L239-L258)、[api.ts:15–25](src/api.ts#L15-L25) |
| 请求行加全部首部行 | 累计 32,768 字节，超出走 431；与单行限制分开 | [AndroidHttpServer.kt:151–175](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L151-L175) |
| HTTP 请求体 | 正常固定长度传输为 2,097,152 字节；超出走 413。按完整 JSON 的 UTF-8 字节计，不按 JS 字符串长度、附件原大小或返回体计 | [AndroidHttpServer.kt:177–188、258](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L177-L188)、[api.ts:26–36](src/api.ts#L26-L36) |
| 文件读取 | 实际文件 4,194,304 字节；GET 的 `maxChars: 64000` 只是客户端请求参数，当前处理器未据此截断 | [App.tsx:508–515](src/App.tsx#L508-L515)、[桥:457–462](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L457-L462)、[文件服务:67–74](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L67-L74) |
| 文件写入 | Kotlin `content.length` 上限 4,194,304 个 UTF-16 单元，不是字节或可见字符；WebChat 要先过请求体限制 | [文件服务:76–89](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L76-L89)、[WorkspaceManager.kt:950–953](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L950-L953) |
| 文件下载 | 实际文件 67,108,864 字节；不等于读文本上限 | [桥:472–484、668](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L472-L484) |

- [文件 PUT](src/App.tsx#L530-L536) 的 `path`、`content`、`append:false` 全部参与 JSON 计数，即使[处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L464-L470)不读取 `append`。例如 700,000 个汉字“汉”的内容占 700,000 个 UTF-16 单元，但仅内容已占 2,100,000 个 UTF-8 字节，HTTP 超限。控制字符和引号还会产生 JSON 转义开销。
- [任务 POST](src/App.tsx#L423-L432) 的 `taskId`、`userMessage`、`userMessageCreatedAt`、`conversationMode`、`attachments` 都被序列化。每个[附件](src/types.ts#L19-L25)的 `fileName`、`mimeType`、`size`、`dataUrl`、`isImage` 都占请求体；[任务处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L318-L329)只取符合条件的图像 data URL，不会退还其他字节。合成的 1,572,864 字节附件，其 Base64 主体已达 2,097,152 个 ASCII 字节，加上前缀与 JSON 一定超限。
- `within` / `over` 只比较指定计数项，缺失、负值、非整数或超出 JS 安全整数范围的外部计数为 `unknown`。这里没有解析畸形 HTTP、验证上传内容、模拟下载或执行命令。响应体、任务事件、交互式 PTY 与文件存储各自独立。

## 离线复核

在已安装冻结依赖的 WebChat 目录使用 Node 24.24.0 和 TypeScript 5.9.2。测试代码只有 `node:test`、`node:assert/strict` 和本地夹具三个运行时导入；夹具只从原版声明做类型导入。测试仅在内存中构造数据。以下首条直接运行 node:test，不派生测试子进程，不要求文件写权限。

```sh
node --permission --allow-fs-read="$PWD/package.json" --allow-fs-read="$PWD/tests/contracts/workspaceBoundary.ts" --allow-fs-read="$PWD/tests/workspaceBoundary.test.ts" --disallow-code-generation-from-strings --experimental-strip-types tests/workspaceBoundary.test.ts
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/workspaceBoundary.ts
node node_modules/typescript/bin/tsc --noEmit
```

结果：新增 16 项全部通过，0 失败、0 跳过；夹具单独 strict 检查和保留的 WebChat 工程类型检查均通过。工程原 tsconfig 不包含测试目录，所以夹具另检。另以隔离目录中的 `tests/*.test.ts` 发现模式核对新增测试，同为 16/16。未把此前 48 项的历史结果相加冒充本轮全量运行。

在隔离的合成副本上每次只改变一处，保留 16 项测试不变。以下 10 个错误副本均引发断言失败，确认不是只测成功分支；错误副本不随提交交付。

| 人为引入的单一错误 | 失败用例数 |
| --- | ---: |
| 略过登记名与客体首段比较 | 1 |
| 略过独立记录与根列表路径比较 | 2 |
| 把首部累计上限当成 8,192 字节 | 1 |
| 用 64,000 代替真实文件读取上限 | 1 |
| 用读取上限代替下载上限 | 1 |
| 用 UTF-8 字节数判断文件写入 | 1 |
| 用 JS 字符串长度判断 JSON 请求 | 3 |
| PUT 计数漏掉 `append:false` | 2 |
| 将 stdout、stderr 字节数相加判断 stdout | 2 |
| 把上限处的等号去掉 | 6 |

本结果只证明合成对照契约可以检测上述差异，不证明生产端已经拒绝这些输入，也不是后端运行、APK 打包或平板验收。
