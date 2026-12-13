# WebChat：同步 Android 内置页面并核对入口

> 这是[提交 67a1446](https://github.com/xiaozhe7772222/tianxuan/commit/67a1446984cdc3f3142868d4ca03a21627ea0086) 的历史快照，下面固定文件名的命令仅适用于该提交。断线修复后的路径和验收命令见[新版记录](WEBCHAT_RECONNECT_ASSETS.md)。

本次只同步[任务接线后的构建](WEBCHAT_TASK_INTEGRATION.md)。根据 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 的完整源码归档核对，`app/src/main/assets/` 共 45 个普通文件：3 个 WebChat 文件，另 42 个与本次无关。同步后仍为 45 个文件，42 个无关文件和 WebChat 的 CSS 都逐字节不变。未修改 Kotlin、Gradle、工作流、权限、签名或原生库。

## Android 从哪里取页面

1. [应用插件](../build-logic/convention/src/main/kotlin/AndroidApplicationConventionPlugin.kt#L8-L17) 应用 `com.android.application`。[app](../app/build.gradle.kts#L239-L246) 依赖 `:runtime`，没有重定向主 assets 源目录。原版整个归档中，只有 [app/src/main/assets/webchat/](../app/src/main/assets/webchat/) 一组同名静态文件。
2. [Application](../app/src/main/java/top/wkbin/tianxuan/TianXuanApplication.kt#L87-L91) 注入 Android Context；[应用模块](../app/src/main/java/top/wkbin/tianxuan/di/TianXuanModules.kt#L21-L34) 包含 [runtimeModule](../runtime/src/main/java/top/wkbin/tianxuan/di/runtime/KoinModule.kt#L307-L319)，后者把 Context 传给 WebChatBridgeServer。
3. [服务入口](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L81-L96) 将 `/` 注册为静态处理器。HTTP 适配器按[最长前缀](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L190-L197)选择处理器。[静态处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196) 对根请求读取 `context.assets.open("webchat/index.html")` 对应资源，对已知扩展名读取 `webchat/$path`。找不到已识别的静态文件会返回 404，不能只改 HTML 或只换 JS。
4. [Vite](vite.config.ts#L4-L14) 使用相对基址 `./`，只输出到 `dist/`。[预览构建](../.github/workflows/tianxuandev-build.yml#L63) 和[正式构建](../.github/workflows/release.yml#L53) 分别调用 Android assemble 任务，所查原版脚本没有单独的 WebChat 构建或复制步骤。不能把本地 `webchat/dist/` 当作 Android 已经内置的文件。

从宿主公布的根 URL 打开网页，HTML 的两个相对引用与 [MIME 表](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatAssets.kt#L25-L35) 逐一对应：

| 请求 | APK 内相对路径 | MIME（均为 UTF-8） |
| --- | --- | --- |
| `/` 或 `/index.html` | `assets/webchat/index.html` | `text/html` |
| `/assets/index-DeXg45G9.js` | `assets/webchat/assets/index-DeXg45G9.js` | `application/javascript` |
| `/assets/index-Y1f61e-E.css` | `assets/webchat/assets/index-Y1f61e-E.css` | `text/css` |

## 同一次提交的资源清单

相对于 `app/src/main/assets/webchat/`。哈希是 SHA-256，按原始字节比较，不对换行符做归一化。

| 变更 | 路径 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 替换前 | `index.html` | 757 | `685ad5c36b1afa9bd48c71a3f4603e75613e9a2f0b5d164fa3bf0b90728d57c1` |
| 替换后 | `index.html` | 742 | `2808fd6396da6f7de95daddc3223ef3b877d04579176dfc1cf77ca4145bd3a67` |
| 删除 | `assets/index-BUyJ-AEA.js` | 230727 | `bae722ff44d124c4f30d80652375a864d7be3aec298f6cd60e452424e3e4293b` |
| 新增 | `assets/index-DeXg45G9.js` | 233697 | `34735e15fb075d07016d3becd2e10092cd99601317505c05f4d0c73e6e127ab3` |
| 未动 | `assets/index-Y1f61e-E.css` | 33313 | `9c3d8fc54e1362ab7b7bd476b4b249a4221405368c13788e211269fefb12169d` |

原始归档的 1,860 个普通文件中，只有旧 HTML 内容引用旧脚本名。新 HTML 的变化为脚本名和移除 15 个回车字节；新脚本包含任务接线的 `refresh_approvals` 和 `reconcile_run`，旧脚本没有这两个标记。脚本和页面均直接使用 Vite 输出，未手工编辑。

## 离线验收

本次在隔离目录按固定版本、此前的任务检查及 React 接线重新构建。Linux、Node 24.24.0、pnpm 10.28.0、TypeScript 5.9.2、Vite 7.1.7，使用原锁文件及已安装的缓存依赖。仓库根目录复核命令：

```sh
(cd webchat && corepack pnpm test && corepack pnpm typecheck && corepack pnpm build)
node --check app/src/main/assets/webchat/assets/index-DeXg45G9.js
diff -r app/src/main/assets/webchat webchat/dist
(cd app/src/main/assets/webchat && sha256sum index.html assets/*)
node --input-type=module <<'JS'
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
const root = "app/src/main/assets/webchat";
const page = readFileSync(root + "/index.html", "utf8");
const refs = [...page.matchAll(/\b(?:src|href)="([^"]+)"/g)].map(m => m[1]);
assert.deepEqual(refs, ["./assets/index-DeXg45G9.js", "./assets/index-Y1f61e-E.css"]);
for (const ref of refs) {
  const path = new URL(ref, "https://webchat.invalid/").pathname;
  assert.ok(readFileSync(root + path).length > 0);
  console.log(path, "-> assets/webchat" + path);
}
JS
```

TypeScript 测试 24 项通过，无失败或跳过；类型检查、Vite 构建（42 个模块）及 JS 语法检查通过。前一个检查点留存的产物、隔离重建结果、Android 源资产三方路径与字节相同。入口两个相对 URL 都解析到存在且非空的文件。上方内联检查只适用于本次固定的两个文件名，URL 仅用于本地路径解析，不发请求。

**待真实云端 APK 生成后**，还需逐项核对包内 `assets/webchat/` 的文件名、数量、解压后字节以及签名、安装和运行结果。本次没有构建、安装或运行 APK，没有启动网络服务，也不能据此声称浏览器、设备、Root 或 chroot 已经验收。
