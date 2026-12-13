# WebChat、WebView 和 Linux 客体的运行边界

**结论：浏览器代码不需要选择 PRoot 或 chroot。** 需要对齐的是工作区标识、原生运行器对命令字段的解释，以及每类操作真正使用的后端。切换 Android 上的执行模式不等于所有会话都切换，设备能直接启动 chroot 也不等于 App 已经接通。这里不更改权限、挂载、脚本、运行器、网页或 APK。

- 发行基线：[v0.46.0，4fd6a50](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)。完整归档 1,860 个普通文件。Kotlin 行号均为此版。
- 修复快照：[0ae073c，断线修复及内置页面同步](https://github.com/xiaozhe7772222/tianxuan/tree/0ae073cbedc6f8612c1a3a9def4b096d4498188e)，表中记为 `reconnect`。WebChat 行号指这一版。以原版加本分支已验证的 WebChat 文件和同一批 Android 静态资源复核，未连接服务、设备、模型或下载站。
- [脚本与页面清单](JS_RUNTIME_SURFACES.tsv)：每条含快照、职责、路径、字节数、SHA-256、三类文本命中次数、静态模块说明符或 HTML 脚本入口。类型导入也计数，保留声明顺序；`-` 表示未找到，`inline` 是页内脚本。产物单列，不与源码合并计数。
- [原生字段清单](ANDROID_RUNTIME_FIELDS.tsv)：19 个指定声明，99 个主构造参数或接口方法参数，逐项列出文件、行号、名称、Kotlin 类型、默认表达式和边界说明。`required` 只表示无默认值，不排除可空类型。计算属性、枚举实例和其他方法不在参数数目中。不是整个 Android 工程迁移完成的证明。

## 1. 逐文件核对执行环境

| 类别 | v0.46.0 | reconnect | 谁执行 |
| --- | ---: | ---: | --- |
| `webchat/src/` 中的 TS、TSX | 14 | 16 | 同源浏览器加载 Vite 产物 |
| `webchat/tests/` | 2 | 7 | 构建机 Node 测试 |
| Vite 配置 / 资源校验器 | 1 / 0 | 1 / 1 | 构建机 Node，不随浏览器运行 |
| 其余独立 JS | 4 | 4 | Android 内置 WebChat 包、WebView hook、vConsole、静态站点各一份 |
| HTML | 9 | 9 | WebChat 源入口和产物各 1，WebView 新标签页 1，官网 4，审查文档 1，许可文件 1 |
| 合计 | 30 | 38 | 各有 1 段内联脚本；静态导入及带来源的导出声明分别为 47、84 条 |

用项目锁定的 TypeScript 5.9.2 解析所有表中独立脚本与内联脚本。两版 `webchat/src/` 的非相对静态导入只有 `react` 和 `react-dom/client`，相对依赖（含样式表）都存在；未发现直接的 `require(...)` 或动态 `import(...)`。校验器使用 Node 内置库，`tests/androidAssets.test.ts` 的 `node:child_process` 只用于测试本地 CLI。不要把测试机的进程能力移到 WebChat。

两版共用同一结论：独立 JS/TS 中按不区分大小写的 `proot|chroot|rootfs` 计数为零。每版 HTML 的 6 次命中都在官网的两页正文，`index.html` 和 `plugins.html` 各 3 次。这里检查的是固定文件类型、直接调用和字面量，不含 Kotlin 字符串生成的脚本、运行时下载内容、第三方依赖目录或动态拼接语义。不能用“零命中”证明不存在间接权限或所有代码都安全。

- [WebChat 请求](src/api.ts#L1-L60)走同源 `/webchat/api`，实时流用 [EventSource](src/hooks/useRealtime.ts)。[ChatPanel](src/components/ChatPanel.tsx#L167-L178) 的 shell/terminal 匹配只决定工具标签和图标，不是执行入口。会话提交仍可触发宿主任务，审批与执行边界必须留在宿主。
- [WebView hook](../runtime/browser/src/main/assets/hook_runtime.js#L17-L37) 绑定的是 [TianxuanHookBridge](../runtime/browser/src/main/java/top/wkbin/tianxuan/runtime/browser/hook/TianxuanHookBridge.kt#L18-L24) 的 `onEvent` 与 `getRules`。此桥未公开 Shell API。[新标签页](../runtime/browser/src/main/assets/newtab.html#L345-L383) 是搜索与导航。[vConsole 加载器](../runtime/browser/src/main/java/top/wkbin/tianxuan/runtime/browser/inject/VConsoleInstaller.kt#L29-L35) 读独立厂商资源。三者不属于 WebChat 协议。
- [官网脚本](../website/script.js) 和文档、许可文件不是 Linux 客体的 Node 程序。构建机的 [pnpm、TypeScript、Vite 版本](package.json) 也不说明平板客体装了哪版 Node。

## 2. 路径：项目身份不能从 Linux 路径推导

以下 Android 相对路径以 [runtime 原生目录](../runtime/src/main/java/top/wkbin/tianxuan/runtime/) 为根。服务端为 [webchat/WebChatBridgeServer.kt](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt)。

| 操作 | 网页实际字段 | Android 实际解释 |
| --- | --- | --- |
| 载入 | [App:293–299](src/App.tsx#L293-L299) 从 `workspace.root.path` 回退到 `workspace.workspace.rootPath`；[ContextPane:48](src/components/ContextPane.tsx#L48) 的缺省文案为 `/workspace` | 244–246 两个字段都为 `/workspace` |
| 列表 | [App:273–280](src/App.tsx#L273-L280) 发 `GET /workspaces?path=…`，使用返回的 `path`、`items` | 421–455 根目录每项为 `name=project.name`、`path=project.linuxPath`、`isDirectory=true`、`size=project.sizeBytes`；子目录按项目名和相对路径重组 `path`，保留 `name`、`isDirectory`，`sizeBytes` 改名 `size` |
| 新会话 | [App:376–385](src/App.tsx#L376-L385) 只对 `/workspace/` 前缀取第一个目录段，作为可选 `workspace` | 267–270、540–556 解析首段并按登记名查找；不通过则会话收到空工作区。文件接口的检查与此不同 |
| 读写 | [App:508–540](src/App.tsx#L508-L540) 读传 `path`、`maxChars: 64000`，取 `content`；写传 `path`、`content`、`append: false` | 457–470 读并不消费 `maxChars`，写不消费 `append`，写入后返回 `saved: true`，发出带 `path` 的 `workspace_changed`。网页[重载当前列表](src/App.tsx#L567-L569) |
| 返回上级、下载 | [App:521–527](src/App.tsx#L521-L527) 以字符串前缀处理上级；[api.ts](src/api.ts#L54-L60) 构造下载 URL | 472–484 下载单独按登记名及规范化根目录校验。前端导航不是授权检查；不得把带凭据的 URL 写进日志或证据 |

**不对称处。** [WorkspaceManager:198–242](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L198-L242) 中登记名与相对目录分别指定，可以不同。546–560、920–929 用实际目录生成内部 `/workspace/…` 或共享 `/sdcard/…` 的客体路径。WebChat 根列表返回后者的路径语义，后续接口却按 `/workspace/<登记名>/…` 解释。别名、多层相对目录、共享存储都不能假设首段等于登记名。该差异是静态源码结论，不是设备上已经复现的故障。

[WorkspaceFileService:52–89、122–158](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L122-L158) 在宿主直接处理文件，包含登记工程和共享空间的不同分支，并检查规范化目录边界；不能假设所有操作都采用与下载相同的授权规则。不要在网页自行改写共享目录前缀、自动选择另一项目或扩展访问范围。建议由宿主提供受授权的稳定项目标识和相对路径，只有宿主能解析为真实目录；身份不一致时停止操作并报告。

**大小也不是同一字段。** `WorkspaceManager:951–952` 的读上限为 4 MiB 字节，写上限为 4,194,304 个 Kotlin UTF-16 代码单元。但 [AndroidHttpServer:177–180、258](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L177-L180) 先对完整请求体的 `Content-Length` 施加 2 MiB 限制，超出返回 413。WebChat 的 JSON 结构、转义和 UTF-8 多字节字符也计入请求体。下载另有 64 MiB 上限（桥 479、668）。不能把 64,000 当作实际截断保证，也不能把 4 MiB 读上限视为网页可回写的容量。

## 3. 原生运行器：按操作而不是按设置判断

[字段表](ANDROID_RUNTIME_FIELDS.tsv)完整覆盖下列指定声明的参数：

- 单次：`ShellCommand` 7、`ShellExecutor.execute` 5、`CommandResult` 6。
- 会话与后台：`TerminalOutput` 2、`SessionConfig` 7、`InteractiveLaunchSpec` 4、`ManagedProcess` 6、`ProcessRegistry.start` 6。
- 健康、权限与挂载：`RuntimeHealth` 5、`PrivilegeState` 6、`PrivilegeInfo` 4、`ShellExecResult` 4、`StorageMountBinding` 6、`ExecutionMode` 6。
- 工作区：`WorkspaceProject` 7、`WorkspaceFileItem` 6。发行环境：`RuntimeInstallRequest` 2、`RootfsUpdateInfo` 6、`DistributionSpec` 4。

[privilege/PrivilegeManager.kt:30–39、59–103](../runtime/src/main/java/top/wkbin/tianxuan/runtime/privilege/PrivilegeManager.kt#L59-L103) 将首选模式、实际模式、校验状态和可用性分开。冷启动校验前先用低权限状态，高权限不可用时保留首选但实际降级。设备有 Root 不代表用户已批准某次操作，更不代表模型获得宿主权限。

| 原生路径 | 源码所见 | 迁移验收必须分开 |
| --- | --- | --- |
| 冷启动、恢复、健康 | [LinuxRuntimeImpl.kt](../runtime/src/main/java/top/wkbin/tianxuan/runtime/LinuxRuntimeImpl.kt) 289–322、367–409 安装或检查 PRoot；[RuntimeHealthChecker.kt](../runtime/src/main/java/top/wkbin/tianxuan/runtime/RuntimeHealthChecker.kt#L92-L103) 13–19、92–103 直接用 PRoot | 健康结果应绑定实测后端、发行版、架构、工作区可写性。PRoot 通过不等于 chroot 通过 |
| 单次命令 | LinuxRuntimeImpl 494–555，只有 `effectiveMode == ROOT` 选择 [ChrootCommandBuilder:32–80](../runtime/src/main/java/top/wkbin/tianxuan/runtime/proot/ChrootCommandBuilder.kt#L32-L80)，否则（含 Shizuku）选择 [ProotCommandBuilder:23–73](../runtime/src/main/java/top/wkbin/tianxuan/runtime/proot/ProotCommandBuilder.kt#L23-L73) | 两个构造器都读 `commandLine`。PRoot 还读 `workingDirectory`、`environment`、`forcePty`；chroot 构造器不读这三项，使用固定初始客体环境。不能把字段缺失当作等价支持 |
| 兼容与构建 | LinuxRuntimeImpl 498、525、536–555 在分支前解析 `useQemuCompatibility` 布局，但只给 PRoot 传 `emulatorBinary`；[WorkspaceBuildRunner.kt](../runtime/src/main/java/top/wkbin/tianxuan/runtime/build/WorkspaceBuildRunner.kt#L481-L488) 481–488、693–700 依赖 PTY 和兼容选择 | 不支持的 PTY、模拟器或目录约束应明确报错。不能从一次普通命令成功推断 Android、Flutter 构建也成功 |
| 超时、输出与取消 | 两支共用 `timeoutMs`、`onOutput`。[ProcessShellExecutor.kt](../runtime/src/main/java/top/wkbin/tianxuan/runtime/shell/ProcessShellExecutor.kt#L19-L47) 19–47 清空后先写宿主默认环境再合并传入值，故传空映射不等于宿主环境为空；输出和错误流可并发回调 | 49–116 自身超时返回 `timedOut`，上游取消可直接抛出；[CommandResult:18](../runtime/src/main/java/top/wkbin/tianxuan/runtime/shell/CommandResult.kt#L18) 仅在退出码 0 且未超时、未中止时成功。必须分别核对输出截断、取消、进程回收，不把丢帧当完成 |
| 交互与 MCP | LinuxRuntimeImpl 578–627、653–721 在原生 PTY 和回退路径均经 PRoot 的 `buildInteractive`，753–776 调整回退终端尺寸也用 PRoot。[LinuxMcpStdioChannel.kt:24–43](../harness/src/main/java/top/wkbin/tianxuan/harness/mcp/LinuxMcpStdioChannel.kt#L24-L43) 先过滤环境，再走 `startSession` | 核对列行尺寸、输入输出与错误流、协议无横幅、敏感环境过滤及退出清理。原生 PTY 不等于 chroot |
| 后台服务 | LinuxRuntimeImpl 779–795 经 [ProcessRegistry.kt:87–112](../runtime/src/main/java/top/wkbin/tianxuan/runtime/shell/ProcessRegistry.kt#L87-L112) 构建 PRoot 的 `ProcessLinuxSession` | 按登记 ID、会话存活、关闭替换和日志归属验收，不以单次执行通过替代后台验收 |

### 客体 Node 与上述三条命令路径

[GenericRecipeInstaller.kt:221–239、269–293](../tools/src/main/java/top/wkbin/tianxuan/runtime/tools/GenericRecipeInstaller.kt#L221-L239) 把启动/验证、交互配置、后台服务分别交给不同入口。工具的 `PATH`、`npm_config_prefix`、`NPM_CONFIG_PREFIX`、数据目录等由原生侧准备。即使同一工具在一条路径可用，也不能推断另两条有相同环境。保留环境白名单，禁止为实现所谓等价而把宿主变量、密钥或权限整包传入。

[RuntimeManager:95–110、193–200](../tools/src/main/java/top/wkbin/tianxuan/core/tools/RuntimeManager.kt#L95-L110) 有发行版包和官方二进制两条路径；[RuntimeBinaryInstaller:24–61、70–89](../tools/src/main/java/top/wkbin/tianxuan/runtime/tools/RuntimeBinaryInstaller.kt#L24-L61) 标注 ARM64 Node 22.22.3 及包装入口；[EnvironmentRepairer:186–214](../runtime/src/main/java/top/wkbin/tianxuan/runtime/doctor/EnvironmentRepairer.kt#L186-L214) 另有 22.14.0 及发行版包回退。[DevEnvironmentSuite:160–184](../core/model/src/main/java/top/wkbin/tianxuan/core/model/DevEnvironmentSuite.kt#L160-L184) 声明 `nodejs`、`npm`，并引用[包管理器安装助手](../app/src/main/assets/scripts/setup_pnpm.sh)。助手允许失败继续，套件检查为 pnpm 或 yarn 其中之一；不能凭完成提示确认二者都可用，也不能反推出设备已安装版本。

## 4. 保持平台中立的验收约束（待实现，不是实机通过）

1. TS 客户端只处理已授权的逻辑项目、相对路径、文件容量/错误和任务状态。按普通目录、别名、嵌套、共享、失效登记、越界、中文及转义的大文件分别验收。不得用客户端字符串前缀代替宿主校验。
2. 可抽离到纯 Rust 的是数据校验、错误分类、时间与整数精度规则。UI 可以显示经过脱敏的结果。不把回调、File、LinuxSession、宿主路径、原始环境或命令构造器变成前端可调用的协议。
3. Android 宿主保留权限确认、挂载选择、目录解析、受控环境、后端选择、进程及 PTY 生命周期。每种模式分别验证初始化、单次、交互、后台、MCP、构建与停止；不支持时明确拒绝，不静默扩权。设备命令行基线、App 原生接线、云端 APK 及平板验收是四种不同证据。

## 5. 复核方法与本次结果

在含本记录的仓库根目录进行。用 Node 24，`webchat` 已按锁文件准备好 TypeScript 5.9.2。令 `TAG_DIR`、`RECONNECT_DIR` 分别指向上述两版的干净 LF 源码目录。命令只使用本地文件，忽略 `.git`、`node_modules` 和 `webchat/dist`，不编译或执行被检查的脚本。它核对脚本/HTML 全集、原始字节与 SHA-256、字面量、语法、说明符、相对依赖及指定 Kotlin 声明的逐行参数。Kotlin 检查只适用这里的固定版式，不是通用 Kotlin 解析器；语义说明仍需对照链接审查。

```sh
node --input-type=module - "$TAG_DIR" "$RECONNECT_DIR" <<'JS'
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join, dirname, resolve } from "node:path";
import { createRequire } from "node:module";
const require = createRequire(resolve("webchat/package.json"));
const ts = require("typescript");
assert.equal(ts.version, "5.9.2");
import { createHash } from "node:crypto";
const [tag, revision] = process.argv.slice(2);
const rows = file => readFileSync("webchat/" + file, "utf8").trimEnd().split("\n")
  .slice(1).map(line => line.split("\t"));
const inventory = rows("JS_RUNTIME_SURFACES.tsv");
const fields = rows("ANDROID_RUNTIME_FIELDS.tsv");
for (const [key, root] of [["v0.46.0", tag], ["reconnect", revision]]) {
  const group = inventory.filter(row => row[0] === key);
  const files = [];
  function walk(dir = "") {
    for (const item of readdirSync(join(root, dir), { withFileTypes: true })) {
      const path = dir ? dir + "/" + item.name : item.name;
      if ([".git", "webchat/dist"].includes(path) || item.name === "node_modules") continue;
      if (item.isDirectory()) walk(path);
      else if (item.isFile() && /\.(?:[cm]?[jt]s|[jt]sx|html?)$/i.test(path)) files.push(path);
    }
  }
  walk();
  assert.deepEqual(files.sort(), group.map(row => row[2]).sort());
  let imports = 0, inline = 0, scripts = 0;
  for (const [, , path, length, digest, engines, roots, api, modules] of group) {
    const raw = readFileSync(join(root, path));
    const text = raw.toString("utf8");
    assert.equal(raw.length, Number(length), path);
    assert.equal(createHash("sha256").update(raw).digest("hex"), digest, path);
    const found = [];
    function parse(code, name) {
      const tree = ts.createSourceFile(name, code, ts.ScriptTarget.Latest, true);
      assert.equal(tree.parseDiagnostics.length, 0, name);
      function visit(node) {
        if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier) {
          const spec = node.moduleSpecifier.text;
          found.push(spec);
          imports++;
          if (path.startsWith("webchat/src/")) {
            if (spec.startsWith(".")) {
              assert(["", ".ts", ".tsx"].some(s => {
                try { readFileSync(join(root, dirname(path), spec + s)); return true; }
                catch { return false; }
              }), path + ": " + spec);
            } else assert(["react", "react-dom/client"].includes(spec), path + ": " + spec);
          }
        } else if (ts.isCallExpression(node) && (node.expression.kind === ts.SyntaxKind.ImportKeyword ||
            (ts.isIdentifier(node.expression) && node.expression.text === "require"))) {
          assert(!path.startsWith("webchat/src/"), path);
          found.push("dynamic:" + (ts.isStringLiteral(node.arguments[0]) ? node.arguments[0].text : "*"));
        }
        ts.forEachChild(node, visit);
      }
      visit(tree);
    }
    if (/\.html?$/i.test(path)) {
      for (const match of text.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi)) {
        const src = match[1].match(/\bsrc=["']([^"']+)["']/i)?.[1];
        if (src) found.push(src);
        else { inline++; found.push("inline"); parse(match[2], path + ".js"); }
      }
    } else {
      scripts++;
      parse(text, path);
      assert.equal(engines, "0", path);
    }
    assert.equal(found.join(";") || "-", modules, path);
    const count = re => (text.match(re) ?? []).length;
    assert.equal(count(/proot|chroot|rootfs/gi), Number(engines));
    assert.equal(count(/\/workspace(?![A-Za-z0-9_])/g), Number(roots));
    assert.equal(count(/\/workspaces(?![A-Za-z0-9_])/g), Number(api));
  }
  assert.deepEqual([scripts, inline, imports], key === "v0.46.0" ? [21, 1, 47] : [29, 1, 84]);
  console.log(key, group.length, "scripts", scripts, "inline", inline, "static", imports);
}
for (const contract of new Set(fields.map(row => row[2]))) {
  const group = fields.filter(row => row[2] === contract);
  const path = group[0][0];
  const source = readFileSync(join(tag, path), "utf8").split(/\r?\n/);
  const name = contract.split(".").at(-1);
  const begin = source.findIndex(s => /\b(?:class|fun)\s/.test(s) && s.trim().endsWith(" " + name + "("));
  assert(begin >= 0, contract);
  const lines = [];
  for (let n = begin + 1; !source[n].trim().startsWith(")"); n++) {
    if (/^(?![/*])\S/.test(source[n].trim())) lines.push(n + 1);
  }
  assert.deepEqual(lines, group.map(row => Number(row[1])), contract);
}
for (const [path, line, contract, field, type, initial] of fields) {
  const source = readFileSync(join(tag, path), "utf8").split(/\r?\n/);
  const prefix = contract.includes(".") ? "" : "val ";
  const suffix = initial === "required" ? "" : " = " + initial;
  assert.equal(source[Number(line) - 1].trim(), prefix + field + ": " + type + suffix + ",");
}
assert.equal(new Set(fields.map(row => row[2])).size, 19);
assert.equal(fields.length, 99);
console.log("Kotlin declarations", 19, "fields and parameters", fields.length);
JS
```

离线通过：

```text
v0.46.0 30 scripts 21 inline 1 static 47
reconnect 38 scripts 29 inline 1 static 84
Kotlin declarations 19 fields and parameters 99
```

[已同步页面的测试与资源证据](WEBCHAT_RECONNECT_ASSETS.md)另计。本次只增加两份表和本说明，不把静态核对记为后端、云构建或平板运行通过。
