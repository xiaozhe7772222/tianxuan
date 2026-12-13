# 天玄 0.46.0：Web、工作流和工具边界核对

基线是 [v0.46.0 的固定提交](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/README.md)（`4fd6a503b33ec1888824957bfdbbd71735716024`）。
以下结论来自该提交，不把后加的 TypeScript 检查或构建说明倒算进旧版。

## 检查范围和证据

- [路径索引](WEB_TOOLS_PATHS.tsv)：逐项记录 432 个文件的分组、仓库路径、字节数和 SHA-256。
- [声明索引](WEB_TOOLS_FIELDS.tsv)：630 条记录，列出来源路径、行号、归属类型、字段、声明类型和缺省规则。它既有数据字段，也有类型别名、继承关系和无输入工具标记，不能把 630 当作业务字段数。
- [任务事件检查](TASK_EVENT_GATE.md) 只处理一个事件族；[构建对照](WEBCHAT_BUILD_PROOF.md) 分开记录网页构建与已打包资源的差异。

这次逐个读取归档中的 1,860 个普通文件进行路径分类。432 个文件是这条工作线的明确范围，不是整个工程的语义审查。程序读取、索引、类型检查、运行测试和真机通过是五种不同的证据。下列代码归属是迁移建议；除独立任务事件检查外，未把此处列出的逻辑改写成新语言。

| 路径分组 | 数量 | 选择规则 |
| --- | ---: | --- |
| webchat | 22 | `webchat/` 全目录，包括锁文件、构建配置和测试 |
| bundled_webchat | 3 | `app/src/main/assets/webchat/` 的 HTML、JS、CSS |
| pages | 16 | 独立 `website/` 全目录 |
| webchat_native | 8 | 路径含 `/webchat/` 的 Kotlin 宿主、运行时和测试 |
| webchat_refs | 15 | 其他 Kotlin 文件中不区分大小写的 WebChat 字样，含注释与装配引用 |
| browser | 89 | `core/browser`、`runtime/browser`、`feature/browser` 及其他 `/browser/` Kotlin 文件 |
| workflow | 54 | 工作流目录、工作流模块和声明中含 WorkflowDefinition 或 WorkflowNodeType 的其余 Kotlin 文件 |
| local_plugin | 31 | `assets/plugins/` 全目录 |
| tools_extensions | 67 | `tools/src/`、工具与技能声明、注册表及 pi 扩展/技能参考文档等，逐项见索引 |
| native_policy | 13 | 其余技能和审批边界文件，逐项见索引 |
| ci | 3 | 仓库 `.github/workflows/` |
| workflow_template | 1 | APK 随附的构建模板，不是第四个仓库工作流 |
| other_scripts_build_docs | 110 | 余下脚本、构建输入、其他语言源文件及 HTML 说明等 |

分组互斥。索引覆盖全部 TS、TSX、JS、HTML、CSS、Shell、Python、PowerShell、BAT、Kotlin DSL、Gradle Groovy、YAML、Java、C、Dart、AIDL 文件及无后缀的 shebang 脚本。普通 Kotlin 源文件只纳入上述范围，不按文件名把所有模块都归到 Web 端。

声明索引的精确含义：

- 用 TypeScript 5.9.2 语法树检查所有 17 个 TS/TSX 文件，得出 116 个显式属性或索引签名、5 个类型别名、1 个继承项。包含组件参数和内联类型，不含从语句推断的运行时对象字段。仅 `src/types.ts` 就有 66 个签名与 4 个别名。索引签名允许扩展键，不代表某个键必填。
- 对工作流、WebChat、浏览器 hook、工具、技能及相关持久化声明的 Kotlin 主构造器做逐字段提取。31 份文件、87 个含字段的类型，得到 471 个数据类参数和 7 个枚举构造参数。每条记录回查原文件行号。没有把方法、计算属性、注解、纯枚举值或普通类的内部状态伪装成传输字段。`required` 只表示构造器无默认值，`String?` 仍可为 null；数据库缺省值以 Room 为准。
- 五份内置 Python MCP 服务用 Python AST 静态解析，不导入也不执行服务，得到 21 项工具声明、28 个命名输入参数及 2 项空属性表。行号指向工具定义起点，不代表命令已执行、工具已连接或权限已获得。

## 哪些可以留在 TypeScript

1. [React 客户端](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/package.json) 使用 TypeScript 5.9.2、React 19.2.4、Vite 7.1.7、pnpm 10.28.0。9 份 TS 和 8 份 TSX 全在这里；其中有两份测试和一份 Vite 配置。可保留组件、草稿、快捷短语、显示格式和浏览器端输入校验。客户端对响应做了 [类型断言](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/src/api.ts)，并不等于已经验证 JSON 的运行时结构。
2. [官网脚本](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/website/script.js) 处理菜单、滚动、元素显示与年份。[Pages 工作流](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/.github/workflows/pages.yml) 直接上传 `website`，并非局域网聊天服务。官网没有必要为了迁移而引入第二条构建链。
3. 四份独立 JS 分别为官网脚本、Android 已打包的 WebChat 脚本、[页面 hook](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/browser/src/main/assets/hook_runtime.js) 及第三方 vConsole。另有 [新标签页内联脚本](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/browser/src/main/assets/newtab.html#L345-L383)，Kotlin 也包含页面求值片段。四份 JS 不等于全部页面逻辑。可把自有 hook 逐步改为 TS 后编译成单文件，保留脚本入口、时序和兼容性测试；不要手改打包后的 JS，也不要把第三方库当自有源码迁移。
4. 只有一份 Dart 文件，位于 [Flutter 项目模板](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/project-template/src/main/assets/templates/flutter/starter/lib/main.dart)。归档中无 `.rs`。Android 主应用仍使用 Kotlin 和 Compose，PTY 的 C 源是 [pty_native.c](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/app/src/main/cpp/pty_native.c)。Rust 和 Flutter 属于目标架构，不能表述成当前实现。

## WebChat 接口逐项对照

以 [生产端路由](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L81-L107)、[JSON 序列化与事件](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L486-L513)、[客户端请求](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/src/App.tsx)、[客户端类型](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/src/types.ts) 和 [宿主映射](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/app/src/main/java/top/wkbin/tianxuan/webchat/TianXuanWebChatAgentGateway.kt) 为依据。
下表写客户端实际使用的方法和 `/webchat/api` 下的路径。它不是服务端拒绝其他方法的证明。

| 方法和路径 | 输入或约束 | 结果和差异 |
| --- | --- | --- |
| POST `/session/bootstrap` | `token` | 匹配则 `authenticated=true`，失败为 401。 |
| GET `/bootstrap` | 需认证 | `authenticated, appName, version, models, quickPhrases, workspace`。模型子项为 `id, name, model, active`；短语为 `id, title, content, description?`；工作区为 `workspace.rootPath` 和 `root.path`。前端类型只声明短语和工作区。响应中 `version` 固定为 1.0，不是 APK 版本。 |
| GET `/conversations` | 需认证 | 按 `updatedAt` 降序，服务端返回 `id, title, mode, createdAt, updatedAt, workspace`；前端还声明了 `summary, lastMessage, messageCount`，并未在此处发出。 |
| POST `/conversations` | `title, mode, workspace?` | 创建时宿主读取标题和已注册工作区；未通过检查的工作区变空字符串。当前模式固定 `normal`，不能把客户端的模式当权限。 |
| DELETE `/conversations/{session}` | 按会话 | 返回 `deleted` 并广播删除通知。 |
| GET `/conversations/{session}/messages` | 客户端附带 `mode` | 由宿主转换消息，见下。 |
| GET `/conversations/{session}/approvals` | 按会话 | 返回待审批列表。九个对外字段与十五个持久化字段有别，见下。 |
| POST `/conversations/{session}/approvals/{request}` | `approved` | `accepted`、可选 `taskId`。受理决定不能视为工具成功，宿主要核对会话和待决状态。 |
| POST `/conversations/{session}/runs` | `taskId, userMessage, userMessageCreatedAt, conversationMode, attachments` | 宿主从附件读取以 `data:image/` 开始的 `dataUrl`，只接受文本或图像；回包为 `taskId, conversationMode, conversation`，未发出客户端可选的 `turnId`。 |
| POST `/tasks/{task}/cancel` | 任务映射到会话 | `cancelled` 表示是否找到任务映射并请求取消，不代表进程已退出。 |
| GET `/events` | SSE | 见下面的事件清单。 |
| GET `/workspaces` | `path`，空值默认为 `/workspace` | `path, items[]`，每项为 `name, path, isDirectory, size`。 |
| GET `/workspaces/file` | `path`；客户端另传 `maxChars` | `content`；此处理器不读取 `maxChars`，不能用它替代服务端字节限制。 |
| PUT `/workspaces/file` | `path, content`；客户端另传 `append=false` | `saved`；此处理器没有读取 `append`。 |
| GET `/workspaces/download` | `path` 和认证 | 返回二进制。服务端核对项目、规范路径与文件类型，单次下载上限 64 MiB。 |

开发环境的 [Vite 代理默认值](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/vite.config.ts) 是本机 8080 端口，[Android 服务默认值](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L44-L53) 是 8899。两者不能直接视为同一地址。配对、认证和敏感数据保留应单独审核。现有客户端会保存配对值，在 SSE 和下载地址中也会使用该值；不要将真实地址、配对值、原始错误正文或审批参数放入测试记录。

### 消息、审批和事件

- 消息外层：`id, user, type, content, createAt, reasoningContent?, isError, isLoading`。未观察到该序列化器写出 `contentId, streamMeta, reasoning_content`。TS 类型对消息和会话 ID 更宽，当前 Kotlin 写的是字符串。
- 消息内容：用户文本含 `text`，可选 `attachments[].{name,dataUrl,isImage}`；助手文本含 `text`。工具调用、结果、能力事件、技能建议及模型切换使用 `type, toolTitle, toolType, status`，依次另含 `arguments`、`output/durationMs?`、`details`、`action/details`、`details/toContextTokens/compacted/foldedMessageCount`。上传附件的 `fileName,mimeType,size,dataUrl,isImage` 与回显附件的三字段不同。
- 审批：[持久化实体](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/src/main/java/top/wkbin/tianxuan/core/database/AgentApprovalEntity.kt) 中 `sessionId, toolCallId, status, resolvedAt, operationId, argsHash` 不属于 [WebChatApproval](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatAgentGateway.kt) 的九字段。只靠前端不能重建授权。旧 `expiresAt=Long.MAX_VALUE` 超过 JS 安全整数，时间、摘要和执行归属以宿主为准。
- SSE：客户端监听 `conversation_created, conversation_updated, conversation_deleted, messages_replaced, chat_task_event, workspace_changed`。当前生产端直接广播创建、删除（均为 `conversationId`）、消息替换（`conversationId, conversationMode, messages`）、任务事件（`taskId, kind, conversationId, approvals?`）、工作区变化（`path`），另发 `ping`。当前源码没有找到 `conversation_updated` 的直接广播调用。任务事件的 `completed` 不是工具成功凭据。

## 工作流、扩展和权限边界

**工作流。** [Kotlin 定义](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/model/src/main/java/top/wkbin/tianxuan/core/model/workflow/WorkflowModels.kt) 有 12 个节点类型。
[内置执行器](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/harness/src/main/java/top/wkbin/tianxuan/harness/workflow/BuiltinNodeExecutors.kt) 声明支持 TRIGGER、TERMINAL_OUTPUT、HUMAN_APPROVAL、BASH_COMMAND、PROCESS_SERVICE、TIANXUAN_BUILD、AGENT_INFERENCE、SUBAGENT_DELEGATE；[另一组执行器](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/harness/src/main/java/top/wkbin/tianxuan/harness/workflow/HostActionNodeExecutor.kt) 覆盖 CONDITION_BRANCH、DELAY、SET_VARIABLE、HOST_ACTION。声明支持不等同于实际运行通过。UI 可迁移画布、表单与时间线；图校验、调度、终止、失败策略和宿主动作须在可信执行端核对。[工作流审批](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/harness/src/main/java/top/wkbin/tianxuan/harness/workflow/WorkflowApprovalBroker.kt) 使用执行和节点标识，不能复用 WebChat 的会话和任务标识。[Room 数据](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/src/main/java/top/wkbin/tianxuan/core/database/WorkflowPersistence.kt) 还包括工作流、执行日志、定时计划三组实体，不能仅同步画布。Android 仍负责系统调度和通知生命周期。

**插件与技能。** [内置工具表](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/app/src/main/assets/registry/tools.json) 有 3 个条目；`assets/plugins/` 有 5 份本地清单、4 个不同的 ID。其中两个目录 [qemu-x86-64-compat](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/assets/plugins/qemu-x86-64-compat/manifest.json) 和 [qemu-x86_64-compat](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/assets/plugins/qemu-x86_64-compat/manifest.json) 声明相同 ID 和版本，只有前者带安装、卸载、核验三份脚本。不能把目录数当成已安装数量。[注册表](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/tools/src/main/java/top/wkbin/tianxuan/core/tools/ToolRegistry.kt) 还会按本地和内置来源合并。27 个 ToolManifest 构造字段、9 个 AgentPlugin 字段和 11 个 AgentSkill 字段属于不同模型；不能只凭 `permissions` 文本授予系统能力。[pi 扩展文档](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/pi_docs/extensions.md) 描述其他项目的 TS 扩展，不能用来证明天玄已加载这些扩展。

**脚本。** 32 份 `.sh` 分布为应用资产 14、插件 12、ops 4、根目录 2。另有 13 个无后缀 shebang 脚本。20 份 `.py` 分布为应用资产 5、ops 9、scripts 3、tools 3。5 个 Python MCP 服务依次声明 APK 工具 6 项、代码图谱 6 项、Git 3 项、SQLite 4 项、网页检索 2 项。保留脚本入口和进程边界；生成 TS 类型不需要把它们改成页面可执行代码。仅登记源码，不启动服务、安装插件或连接外部模型。

**浏览器。** [Android WebView](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/browser/src/main/java/top/wkbin/tianxuan/runtime/browser/engine/AndroidWebViewFactory.kt) 启用 JavaScript、禁用文件和内容访问；[桥](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/browser/src/main/java/top/wkbin/tianxuan/runtime/browser/hook/TianxuanHookBridge.kt) 只声明 `onEvent` 和 `getRules` 两个 JS 接口。[事件管道](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/browser/src/main/java/top/wkbin/tianxuan/runtime/browser/hook/HookEventPipeline.kt) 对输入按 UTF-8 检查 512 KiB 上限，通道容量 512，溢出丢最旧事件。这不是上一个检查点 WebChat 自设的 256 KiB 限制。页面数据不能被当成宿主命令、Root 许可或可信审批决定。

**建议的迁移次序。** 保留 React 局域网页面；Dart 端只做已明确的 UI 与状态投影。先把 ID、时间、枚举、可空与缺省值写成同一批契约测试，再将纯校验、规范化和调度状态机迁入 Rust。迁移期间继续以既有宿主为唯一授权执行端，Rust 实现达到对照门槛后再切换，避免两个执行端同时写入。WebView、Android 权限、系统服务、通知、Room 过渡、文件访问和 PTY 生命周期继续经受限的原生适配层。平板拥有 Root 不改变单次操作的授权范围。

## 可复查的只读检查

从 [GitHub 固定发行版归档](https://codeload.github.com/xiaozhe7772222/tianxuan/tar.gz/refs/tags/v0.46.0) 取得压缩文件后，在包含两份索引的目录运行以下 Python 3.10+ 代码。它只读归档，不解包到磁盘，不执行其中的脚本。实际输出为 `1860 432 630`。它复核路径、摘要、指定后缀的全覆盖、字段定位与统计，不代替完整编译、业务行为对照或权限测试。

```sh
python3 - /path/to/tianxuan-v0.46.0.tar.gz <<'PY'
from collections import Counter
from hashlib import sha256
from pathlib import Path, PurePosixPath
import sys, tarfile

def read(name):
    lines = Path(name).read_text(encoding="utf-8").splitlines()
    keys = lines[0].split("\t")
    return [dict(zip(keys, line.split("\t"), strict=True)) for line in lines[1:]]

paths = read("WEB_TOOLS_PATHS.tsv")
fields = read("WEB_TOOLS_FIELDS.tsv")
with tarfile.open(sys.argv[1], "r:*") as archive:
    assert archive.pax_headers["comment"] == "4fd6a503b33ec1888824957bfdbbd71735716024"
    blobs = {str(PurePosixPath(*PurePosixPath(it.name).parts[1:])): archive.extractfile(it).read()
             for it in archive if it.isfile()}
assert len(blobs) == 1860
seen = {row["path"] for row in paths}
assert len(seen) == len(paths) == 432
extensions = ".js .jsx .mjs .cjs .ts .tsx .css .html .py .sh .ps1 .bat .kts .gradle .yml .yaml .java .c .dart .aidl".split()
for name, body in blobs.items():
    suffix = PurePosixPath(name).suffix
    if suffix in extensions or (not suffix and body.startswith(b"#!")):
        assert name in seen, name
for row in paths:
    body = blobs[row["path"]]
    assert int(row["bytes"]) == len(body)
    assert row["sha256"] == sha256(body).hexdigest()
for row in fields:
    assert row["path"] in seen
    src = blobs[row["path"]].decode("utf-8-sig").splitlines()
    idx = int(row["line"]) - 1
    assert 0 <= idx < len(src)
    if row["spec"] in ("KT.data", "KT.enum", "TS.field"):
        assert row["field"] in src[idx], row
assert Counter(r["spec"] for r in fields) == {
    "TS.field": 116, "TS.base": 1, "TS.alias": 5, "KT.data": 471, "KT.enum": 7,
    "MCP.param": 28, "MCP.empty": 2,
}
assert len({(r["path"], r["owner"]) for r in fields if r["spec"].startswith("MCP.")}) == 21
print(len(blobs), len(paths), len(fields))
PY
```
