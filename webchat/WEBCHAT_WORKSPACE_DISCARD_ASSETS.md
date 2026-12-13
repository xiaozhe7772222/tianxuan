# 同步 WebChat 旧切换确认失效保护

基于[失配保护与跨项目确认资源](WEBCHAT_WORKSPACE_SELECTION_ASSETS.md)，本次纳入[原文件刚失配时撤回原丢弃决定](WEBCHAT_WORKSPACE_DISCARD.md)。只更新 [v0.46.0 静态处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196)使用的 HTML 与脚本及本记录，不改 CSS、宿主、权限、工作流或依赖。

## 文件变化

相对于 `app/src/main/assets/webchat/`，按原始字节计算：

| 操作 | 路径 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 替换前 | `index.html` | 742 | `01183edfbfda9aff1dec7ba194b8e147e5440fdcf7218f29eb53386ab10caf34` |
| 替换后 | `index.html` | 742 | `2e642b59243cf7038e6f96f2f27c0ad94846a512b7b38303455cfedccbadc49a` |
| 删除 | `assets/index-kAay8yvs.js` | 246906 | `4c8456aebaef395a1df3800bb85d1c9693c5088907e93fdad2a2f35e4a8b53fa` |
| 新增 | `assets/index-BND2r9nF.js` | 247022 | `88f6a7afaba74c7719af72e2d2bf8071e41cec6849456a8c24812e2265fecf61` |
| 保留 | `assets/index-CVpL7kL5.css` | 34647 | `da1ab52ddfe490a642fc881055e3b74686e7647420f8a226370bf7b274cc1ff3` |

HTML 仅脚本名称不同。`./assets/index-BND2r9nF.js`、`./assets/index-CVpL7kL5.css` 两项均可解析；旧脚本不可保留。三文件共 282411 字节。前后 Android 主资源各 45 个普通文件，其中 43 个路径和字节一致，包括此 CSS 及其余 42 个非 WebChat 文件。

## 离线复验

在有冻结依赖的独立副本使用 Node 24.24.0、TypeScript 5.9.2、Vite 7.1.7。仓库根目录：

```sh
(
  cd webchat
  node node_modules/typescript/bin/tsc --noEmit
  node node_modules/vite/bin/vite.js build --outDir dist-a
  node node_modules/vite/bin/vite.js build
  diff -r dist-a dist
  node --experimental-strip-types --test tests/*.test.ts
  node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
)
node --check app/src/main/assets/webchat/assets/index-BND2r9nF.js
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist
diff -r app/src/main/assets/webchat webchat/dist
```

- 两次 Vite 构建各转换 46 个模块，产物逐字节相同。旧资源对新 dist 在入口处不匹配；同步后 Android、dist-a、dist 一致。脚本含旧切换确认失效提示，并保留失配、迟到回执、跨项目和原项目提示，以及此前的目录核对、保存容量与失联保护提示。
- 新旧合成三文件 ZIP 对应本版各自通过。新版同时对 dist 和新 ZIP 通过，交叉对旧 ZIP 报 `APK content differs: index.html`。同步后全量测试 192/192，0 跳过；双类型检查、脚本语法和[静态资源校验](scripts/verifyAndroidAssets.mjs)通过。

合成 ZIP 仅核对路径和字节，不是已签名 APK 或平板实测。取得真实 APK 后，在与该构建物一致的源码和 dist 下另跑 `node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist --apk "$APK_PATH"`。
