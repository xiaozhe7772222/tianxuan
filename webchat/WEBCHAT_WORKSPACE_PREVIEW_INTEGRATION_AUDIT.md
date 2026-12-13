# 集成前审查：只读预览必须绑定当前目录和当前读取方

**当前结论：默认关闭，尚未接入。** [目录错位修正](WEBCHAT_WORKSPACE_PREVIEW_DIRECTORY.md)已在独立组件中阻断下文的旧行反例。[控制器和测试适配](WEBCHAT_WORKSPACE_PREVIEW_PORT.md)补齐后，可在同一份 Git 源码上复跑。本页不改变产品。

## 0.1.10 的实际集成门

对照 [平板 0.1.10+11 源候选](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/PREVIEW_0.1.10.zh-CN.md) 与 WebChat 修复提交。以下为 **Git 树**，不是 APK 内文件，也不是本次构建结果。

| 源提交 | `webchat` | 顶层 `app/src/main/assets/webchat` |
| --- | --- | --- |
| v0.46.0 `4fd6a50`、平板 `ac98835` | `b7e27fd6605149fee5f73468955545ee13b290d5` | `fd3e5a0f32848a052b38bcee1af90e8e493d4c63` |
| WebChat `04d40f2` | `1839d0c9508e641bb5d4142dab895dd36092541f` | `079dc03cf4d4ca8e08406fbad4b9fb8f3e55373f` |

- [平板入口](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/lib/main.dart#L9-L35)只建立示例工作区。[Android 入口](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/android/app/src/main/AndroidManifest.xml#L1-L28)使用 FlutterActivity；[构建模块](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/android/app/build.gradle.kts#L1-L51)、[Flutter 声明](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/pubspec.yaml#L1-L18)和[原生库暂存](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/tool/stage-native.mjs#L6-L19)均未把顶层应用的 WebChat 资源送进平板壳。两个分支中存在旧 `app/` 不等于平板打包了它。
- WebChat 分支没有 `tablet_app/`。从 [main.tsx](src/main.tsx) 追踪转译后的本地静态导入，22 个 TS/TSX 文件中 19 个可达，包括 ContextPane；另三个是纯类型 types.ts、独立预览和它的控制器。预览局部 CSS 不可达。顶层资源最后同步于 [0b2ee7a](WEBCHAT_WORKSPACE_NOTICE_ASSETS.md)，之后 ContextPane 也变过，不能拿旧校验代表当前源码。

**集成必须逐项通过：**

1. **入口与手势。** 先选定目标壳及独立可信的只读入口。无此能力时不挂载；有能力时用户先点“进入只读预览”，再点当前文件才允许获取一次。启动、进入、复核、恢复焦点均不得读文件。退出、失焦、切换所有者时撤下正文，拒收旧结果，草稿和保存计数不变。
2. **绑定与撤销。** 由宿主把授权会话、登记项目、完整列表代次、行身份和读取方绑定到同一个当前对象。每次列表或授权更替必须换一组不可变输入或卸载，不能原地改数组。除下文旧行反例，还须拒绝“B 路径正确但读方来自 A”、同路径换对象、过期回执和撤销后迟到结果。浏览器的字符串检查不具备这些能力；现无生产适配器。
3. **不可借用单文件通道。** 另一套[未注册的 Dart 选择器](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/lib/preview_text_action.dart#L17-L26)使用[附件代次和请求编号](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/lib/src/selected_text_channel.dart#L3-L38)，不含目录、工作区授权或可撤销的 WebChat 文件回执。两端也不能仅凭严格 UTF-8 就互换：[Dart 明确拒绝 NUL](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/lib/src/selected_text_channel.dart#L98-L115)，[已有反例](https://github.com/xiaozhe7772222/tianxuan/blob/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app/test/preview_text_action_test.dart#L864-L896)为 `41 00 42`；[TS 内存夹具](tests/contracts/workspaceUtf8.ts#L25-L53)对相同三字节返回 `checked` 和原字符串。本次只在 TS 合成夹具重放，未运行 Dart。接入前须明确定义并一致执行文本范围，不能静默删改原文。
4. **编译、暂存、验包分开过门。** 在同一集成提交上从干净副本按锁检查类型和全部测试，再构建 Vite，核对入口、样式及每项原始字节。明确从 `webchat/dist/` 到目标壳的复制步骤和实际加载路径，再从该次云端 APK 独立比对。现有[脚本](scripts/verifyAndroidAssets.mjs#L11-L43)固定比较顶层 `app/` 与包内 `assets/webchat/`，只接受 HTML、单 JS、单 CSS；平板另用路径或分包时须先核准对应校验，不能用旧壳、合成 ZIP 或 AOT 文件代替。包名、版本、签名和设备交互另验。

### 固定输入复核

在含下列提交的本地仓库根目录执行，不下载缺失对象：

```sh
(
export GIT_NO_LAZY_FETCH=1 GIT_ALLOW_PROTOCOL=none
for rev in 4fd6a503b33ec1888824957bfdbbd71735716024 ac9883508685717e4e490009c24c1fcad10776c1 04d40f2f3dc23bdfe886c12bb22b9ca6c5748952; do
  git rev-parse "$rev:webchat" "$rev:app/src/main/assets/webchat"
done
git diff --no-renames --name-status 2b94b99 04d40f2 -- webchat
git diff --no-renames --name-only 0b2ee7a 04d40f2 -- webchat/src app/src/main/assets/webchat
)
```

`2b94b99` 中 103 个 WebChat 文件逐一核对后，面板测试报 `ERR_MODULE_NOT_FOUND`、项目类型检查报 `TS2307`。补齐四个文件后逐一比对 `04d40f2` 的 105 项，未覆盖后来组件或面板测试。平板侧逐一匹配 `ac98835` 的 tablet_app 57 项、Flutter UI 92 项、三个 Rust 子树 124 项。以上是源输入比对，不是编译或运行这些平板模块。

在 `04d40f2` 的 webchat 目录中使用 Bash，项目和补充类型检查通过，以下九个测试文件共 272/272（含面板 77 项）；本次没有 Android 资源原件，未跑 androidAssets.test.ts、Vite、APK、服务或设备。

```sh
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --allowImportingTsExtensions --target ES2022 --module ESNext --moduleResolution Bundler --jsx react-jsx --lib ES2022,DOM,DOM.Iterable --skipLibCheck src/App.tsx src/components/SafeWorkspacePreview.tsx tests/contracts/*.ts tests/support/*.ts
node --experimental-strip-types --test tests/{conversationDraft,quickPhrases,taskEntry,taskEventGate,taskPanel,taskRecovery,taskUiState,workspaceBoundary,workspaceUtf8}.test.ts
node --experimental-strip-types --input-type=module <<'JS'
import assert from "node:assert/strict";
import { syntheticUtf8File } from "./tests/contracts/workspaceUtf8.ts";
import { limits } from "./tests/contracts/workspaceBoundary.ts";
const f = syntheticUtf8File(Uint8Array.of(65, 0, 66), limits);
const receipt = f.boundary.open();
assert.equal(receipt.kind, "checked");
assert.equal(f.boundary.editorText(receipt), "A\0B");
assert.equal(f.fixture.stages(), 0);
JS
```

## c641983 可读性与抽屉改动后的离线复核

[本次源](https://github.com/xiaozhe7772222/tianxuan/tree/c641983344b87f73e44335d81b42203f25bb4d66/webchat)的 Git 树为 `ede77b8a71d36a9acbf4fdab1682cf78c3f1cdfe`。沿用下节工具链和锁文件，两份干净副本各核对 106 项、通过类型检查并用 Vite 转换 46 个模块。两份 dist 与内存构建逐字节一致，HTML 引用、JS 语法通过；App、会话列表、聊天及普通工作区已进入脚本，独立只读预览仍未接入。共 **289,895 字节**，在 webchat 下执行 `wc -c dist/index.html dist/assets/*` 和 `sha256sum dist/index.html dist/assets/*` 可核对：

| dist 路径 | 字节 | SHA-256 |
| --- | ---: | --- |
| `index.html` | 742 | `262e9e9be4c3af544a1f2afadc5004204d9658da7cad46713cf4ed5ca54f7cc3` |
| `assets/index-Bzsx0jLP.css` | 37587 | `f68cc8c0e75d5e5bf82c1690f79559f43dd0c0bb86b8826eb8d7f02dc6a2e166` |
| `assets/index-Ye-lhpKZ.js` | 251566 | `6e7db2a098d88d267dc1bfebbd76b3455ef55d34476f8c06b69d5f9ba92d8e9e` |

全量 323/323。仅在测试副本用产物 CSS 替代源码 CSS，工作区布局、保存反馈、会话筛选和抽屉 35/35；组件仍为源码，非浏览器或平板实测。对原 Android 三项资源运行 `node scripts/verifyAndroidAssets.mjs --dist dist` 仍报 `Vite bytes or path differ: index.html`。旧脚本及样式引用仅能核对 1,948 条路径中的 173 条，未删除、替换或打包资源。

## 9f77870 的离线构建准入：产物可复现，现有静态树不匹配

本节补验上次缺失的旧资源和生产构建；**没有同步 Android 源资产，也没有构建或验证平板 APK**。固定输入为 `9f778700f0c267593a91a7017049e7926276cd02` 的 `webchat` 树 `563b25cada43c8106707c7f14c006466beeea3cf`。使用 Node 24.24.0、TypeScript 5.9.2、Vite 7.1.7 和已有离线依赖；pnpm 锁文件 SHA-256 为 `da9721ea679286828e3e7cce1cb9c302667a0311fcdaf378c74d92da7ec61e2f`。

1. 逐项匹配 [0b2ee7a](WEBCHAT_WORKSPACE_NOTICE_ASSETS.md) 的 20 个 src 文件及 HTML、CSS、package.json、锁文件、两份构建配置和校验脚本。离线重建的三项资源逐项计算 Git blob ID，与 9f77870 顶层 Android 源资源完全相同，故可在隔离副本中还原旧基准。
2. 两个独立目录分别核对当前全部 105 个文件、运行项目类型检查和 Vite 生产构建。各转换 46 个模块，三项输出路径和原始字节逐一相同，脚本语法通过，共 284,389 字节。HTML 只改脚本名，CSS 未变。
3. 两套隔离副本分别使用原资源和临时新资源，十个测试文件各 288/288，不相加。旧基准对新 dist **仍失败**：`Vite bytes or path differ: index.html`。资源单测不能代替构建后比较。另一副本只把第一份 dist 临时放入校验目录，对第二份 dist 及同版合成 ZIP 一起通过；换成旧 ZIP 时如期拒绝。合成包仅含这三项资源，不是 APK。

| 相对 dist 路径 | 字节 | SHA-256 |
| --- | ---: | --- |
| `index.html` | 742 | `579b11dc083c0df5baf215ba82399915d6fc58a2ffe6b54b402190a95ca6f2a5` |
| `assets/index-BaX3duS9.js` | 249000 | `bcf6c9c359e2ed8e140ff3071fc99ccc58ed055ed7137dd4f279486977b8ac23` |
| `assets/index-CVpL7kL5.css` | 34647 | `da1ab52ddfe490a642fc881055e3b74686e7647420f8a226370bf7b274cc1ff3` |

在固定提交、具备原锁依赖及顶层 Android 旧资产的全新隔离副本中，以下命令从 webchat 目录执行。最后一条在原树应报上述差异。程序化构建同时核实实际输出模块：ContextPane 已进入脚本，但独立只读入口、其样式和控制器没有进入。这些是构建事实，不代表任何手势、真实读取或平板可读性已验收。

```sh
node node_modules/typescript/bin/tsc --noEmit
node node_modules/vite/bin/vite.js build
node --check dist/assets/index-BaX3duS9.js
node --experimental-strip-types --test tests/*.test.ts
node --input-type=module <<'JS'
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { build } from "vite";
const { output } = await build({ build: { write: false }, logLevel: "error" });
assert.equal(output.length, 3);
for (const item of output) {
  const bytes = Buffer.from(item.type === "chunk" ? item.code : item.source);
  assert.ok(bytes.equals(readFileSync("dist/" + item.fileName)), item.fileName);
}
const modules = output.filter(item => item.type === "chunk").flatMap(item => item.moduleIds);
assert.ok(modules.includes(resolve("src/components/ContextPane.tsx")));
for (const file of ["components/SafeWorkspacePreview.tsx", "components/SafeWorkspacePreview.css", "workspacePreview.ts"]) {
  assert.ok(!modules.includes(resolve("src/" + file)), file);
}
console.log("dist matches; ContextPane present, independent preview absent");
JS
node scripts/verifyAndroidAssets.mjs --dist dist
```

**同步前仍需核对旧引用。** 在 105 项 webchat 输入及还原的 3 个旧静态文件内，旧脚本名仅出现在旧 HTML 和历史说明。当前未逐字节检查全仓 1,947 条路径的内容，不能据此断言其他模块没有引用。未删除旧 JS、修改入口或接入宿主。

下方保留修正前的接点分析和合成反例，便于同条件对照。

在 #22H 的**验证副本**中，独立组件切换目录时会撤下旧面板，但调用方若把 A 已审核的条目继续作为 B 的输入，重新进入 B 后的新按钮仍可展示 A 的正文。这不是对已部署服务或真实权限的结论。

## 最小生产接点与准入条件

| 文件 | 已有职责 | 接入前必须满足 |
| --- | --- | --- |
| [main.tsx](src/main.tsx#L1-L8)、[App.tsx](src/App.tsx#L904-L935) | 入口仅挂载 App。原工作区用 ContextPane，不传只读参数，也没有 SafeWorkspacePreview 入口 | 未获得独立可信的只读能力时不挂载。即使将来可用也要求用户显式进入、再点文件。不得覆盖草稿、复用写回调或在同页挂载冲突的固定控件 ID |
| [App.tsx 的最新列表](src/App.tsx#L339-L379)、[workspaceRoots.ts](src/workspaceRoots.ts#L31-L67)、[workspaceChildren.ts](src/workspaceChildren.ts#L31-L59) | 检查请求代次、返回目录、根登记对应、子项直接归属和重名 | 当前目录、完整审核结果与每行的读取能力必须来自同一份仍有效的列表。目录切换不能只换标题；审核失败不得沿用旧读取方。不可从名称猜路径、修正用户路径或把列表状态当授权 |
| [workspacePreview.ts](src/workspacePreview.ts#L3-L17)、[原回执复核](src/workspacePreview.ts#L93-L108) | 只读接口约束获取、打开和复核。只认原读取方确认的对象，复核失败要求另一次显式选择 | 可信宿主须把授权会话、登记项目、文件身份及本次读取绑定到可撤销的真实回执。对象外形、路径、时间、等长内容均不能替代回执；无效或未知则不显示 |
| [types.ts](src/types.ts#L118-L120)、[api.ts](src/api.ts#L24-L61)、[旧文件读取](src/App.tsx#L624-L646) | 旧文件响应只有可选 content，泛型断言不是验证 | 不能直接把旧 JSON、普通 2xx、写入回执或[路径通知](src/App.tsx#L729-L742)转换为只读能力。当前没有生产回执适配器 |
| 旧 [WebChatBridgeServer.kt:457–462](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L457-L462)、[WorkspaceFileService.kt:67–74](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L67-L74)、[WorkspaceTextDocument.kt:34–41](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceTextDocument.kt#L34-L41) | [既有 v0.46.0 字节证据](WEBCHAT_WORKSPACE_UTF8_READ.md)区分旧桥的宽松读取与另一条严格文档路径 | 必须在持有原字节的一侧执行授权、读取上限和严格解码。无法验证时拒绝或标为不支持。真实 U+FFFD 仍合法；浏览器不能补判原始字节 |
| [SafeWorkspacePreview.tsx](src/components/SafeWorkspacePreview.tsx#L101-L146)、[ContextPane.tsx](src/components/ContextPane.tsx#L111-L192)、[局部样式](src/components/SafeWorkspacePreview.css) | 独立视图、焦点、退出、回执复核与只读展示 | 输入变化、失焦、退出、授权失效必须撤下旧视图。不能靠本地取消声称远端已经停止。保留编辑器、聊天及目录刷新原行为 |
| [verifyAndroidAssets.mjs](scripts/verifyAndroidAssets.mjs)、[Android WebChat 静态入口](WEBCHAT_ANDROID_ASSETS.md) | 旧应用从 app/src/main/assets/webchat 读取资源 | 另行核验实际生产入口、构建产物、资源和目标安装包；仅有源码或组件测试不能说明已进入 APK |

## 既有覆盖和遗漏

- [回执错配与过期](tests/taskPanel.test.ts#L1018-L1098)、[生命周期](tests/taskPanel.test.ts#L1121-L1282)、[显式复核](tests/taskPanel.test.ts#L1531-L1667)均不能证明当前目录和输入行相配。
- [原切换测试](tests/taskPanel.test.ts#L1350-L1369)核对切换时撤下旧正文、旧回调失效；**没有在不同目录重新进入后点击新生成的行**。[控制器选择检查](src/workspacePreview.ts#L35-L60)只核对本次对象、原先的 ready 状态和非目录标记，没有验证该状态是相对于哪一层目录得到的。
- 真实目录的当前授权仍须由宿主判断。客户端可以拒绝明显不相配的输入，但不能由此推断同名目标、同一路径或同一字符串永久对应某个文件。

## 三组内存对照

先在 A 打开 same.txt，切到 B，确认上一帧撤下、旧按钮失效。以下只统计切换后重新进入并点击**新画面中启用的行**产生的增量。两份合成内容均合法，回执均由各自实例核验。没有暂存或保存。

| 给 B 的输入 | 按钮 | A 获取/打开 | B 获取/打开 | B 标题下正文 |
| --- | --- | --- | --- | --- |
| B 审核通过的同名行和 B 读取方 | 可用 | 0/0 | 1/1 | B，符合预期 |
| 把 A 行按 B 重新审核，状态 mismatch | 禁用 | 0/0 | 0/0 | 空，符合预期 |
| 原样沿用已在 A 通过的行和读取方 | 可用 | 1/1 | 0/0 | A，**违反预期** |

此反例是集成方传入了不相配的行与目录，不能推导出当前 App 已有这条入口。后续防护应在获取前核实整组归属，不得将原来已拒绝的行升级为可用；不自动打开、重试、改写路径或另找读取方。

## 复跑修正前的红测

原 #22H 验证副本含当时未单独提交的控制器，不可直接用旧 Git 检出替代。固定修正前输入 SHA-256：

- src/workspacePreview.ts：`0335538f4edab205c462ef4b49e0b37e3046a49d56b06e54924f249804a7145e`
- src/components/SafeWorkspacePreview.tsx：`097802257106a4cb783beafa1182728535fb4abf604cc1f36f7464c94c932746`
- tests/taskPanel.test.ts：`408c2dc993ed17659c220d66d260a0d3cd4c7abf1fc0b09f889b0f82dfb63bd2`

Node 24.24.0、React 19.2.4、TypeScript 5.9.2。在包含下列审查文件及 `04d40f2` 源码与测试的 webchat 目录中使用已有依赖及本地 Git 对象。默认复跑修正后 3/3；要复现原反例，先执行 `export PREVIEW_AUDIT_RED=1` 再运行同一段命令，此时仅在临时副本中换回上述旧组件和面板测试，预期 2 过 1 失败，退出码 1。再次跑修正后对照前先 `unset PREVIEW_AUDIT_RED`。

```sh
(
set -euo pipefail
audit=$(mktemp -d)
cp -R src tests package.json styles.css "$audit/"
ln -s "$PWD/node_modules" "$audit/node_modules"
if [ "${PREVIEW_AUDIT_RED:-0}" = 1 ]; then
  old=a3e6d840a9d590f0c90ddb2cc7badd9a4031b9f2
  for item in src/components/SafeWorkspacePreview.tsx tests/taskPanel.test.ts; do
    GIT_NO_LAZY_FETCH=1 GIT_ALLOW_PROTOCOL=none git show "$old:webchat/$item" > "$audit/$item"
  done
fi
awk '/^\x60\x60\x60ts$/ {on=1;next} /^\x60\x60\x60$/ {on=0} on' WEBCHAT_WORKSPACE_PREVIEW_INTEGRATION_AUDIT.md >> "$audit/tests/taskPanel.test.ts"
(cd "$audit" && node --experimental-strip-types --test --test-name-pattern='^audit preview directory:' tests/taskPanel.test.ts)
)
```

```ts

// Only synthetic rows returned by the real reviewer, never fabricated ready flags.
for (const mode of ["matched", "reviewed-again", "carried-over"] as const) {
  test("audit preview directory: " + mode, async () => {
    const { reviewWorkspaceChildren } = load("../workspaceChildren");
    const other = "/workspace/other";
    const [a] = reviewWorkspaceChildren(previewDirectory, [
      { name: "same.txt", path: previewDirectory + "/same.txt", isDirectory: false },
    ]);
    const [b] = reviewWorkspaceChildren(other, [
      { name: "same.txt", path: other + "/same.txt", isDirectory: false },
    ]);
    const [reviewedAgain] = reviewWorkspaceChildren(other, [a]);
    assert.deepEqual([a.childStatus, b.childStatus, reviewedAgain.childStatus], ["ready", "ready", "mismatch"]);
    const first = previewSource(new TextEncoder().encode("BODY_A"));
    const second = previewSource(new TextEncoder().encode("BODY_B"));
    let askA = 0, askB = 0;
    const forA = async () => { askA++; return first.access; };
    const forB = async () => { askB++; return second.access; };
    const initial = [{ row: a, acquire: forA }];
    const instance = mountedPreview(initial);
    try {
      instance.render().toggle.props.onClick();
      const original = instance.render().controls.rows[0];
      await original.props.onClick();
      assert.match(instance.render().markup, /BODY_A/);
      const next = mode === "matched" ? [{ row: b, acquire: forB }]
        : mode === "reviewed-again" ? [{ row: reviewedAgain, acquire: forA }] : initial;
      const transition = instance.replace(other, next);
      assert.doesNotMatch(transition.markup, /BODY_A|workspace-panel/);
      await original.props.onClick();
      assert.deepEqual([askA, first.opens()], [1, 1]);

      instance.render().toggle.props.onClick();
      const reopened = instance.render();
      assert.ok(reopened.markup.includes(other));
      const row = reopened.controls.rows[0];
      const enabled = !!row && !row.props.disabled;
      if (enabled) await row.props.onClick();
      const markup = instance.render().markup;
      const observed = {
        enabled, askA: askA - 1, openA: first.opens() - 1, askB, openB: second.opens(),
        displayA: markup.includes("BODY_A"), displayB: markup.includes("BODY_B"),
        stages: first.fixture.stages() + second.fixture.stages(),
      };
      console.log(mode, JSON.stringify(observed));
      const valid = mode === "matched";
      assert.deepEqual(observed, {
        enabled: valid, askA: 0, openA: 0, askB: Number(valid), openB: Number(valid),
        displayA: false, displayB: valid, stages: 0,
      });
    } finally {
      instance.unmount();
    }
  });
}
```

这里仅运行实际组件方法、内存事件和 React 静态渲染。未改 App、协议或正式测试，未读取用户文件、启动服务、下载资源或制作 APK。
