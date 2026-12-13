# 将停止和提交回执修复同步到 Android 内置 WebChat

基线：[v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)、[0ae073c 的断线版资源](WEBCHAT_RECONNECT_ASSETS.md)。本次生产输入含[停止回执](WEBCHAT_CANCEL_RECEIPT.md)与[任务提交回执](WEBCHAT_RUN_RECEIPT.md)两项客户端修复。宿主[静态处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196)仍从 `context.assets` 的 `webchat/` 打开页面及其资源，本次不改后端、Android 权限、构建依赖或签名配置。

## 文件清单

相对 `app/src/main/assets/webchat/`。下列 SHA-256 对原始字节计算，旧脚本不得留在打包目录。旧版核验文档中的脚本文件名只适用于该旧提交。

| 操作 | 路径 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 替换前 | `index.html` | 742 | `84d79156298fddc03de0767352121878d78ae794b92c9764a2845ffc592951ff` |
| 替换后 | `index.html` | 742 | `e0d88f49eeba9a91f7b2dedb42430ff1aea99fa663ed20159a0bf89a17a67db9` |
| 删除 | `assets/index-BLwTASnJ.js` | 235617 | `c101181a43999c8b690f7e2c19d0b76f697a6dc60c4cb91f90bc97b0b378fa75` |
| 新增 | `assets/index-BeM4f7I9.js` | 237027 | `57665d5fc7b1adadf96c5e96e0cf221d58e381d9dbf66e81148ea5b6d305920b` |
| 保留 | `assets/index-Dv6xYJ81.css` | 33526 | `8cdfe1bac75486b30f174f2c0a66b4e00a57adb41504ee50a55039beefd0f776` |

两份 HTML 仅模块文件名不同；新版 `./assets/index-BeM4f7I9.js` 和 `./assets/index-Dv6xYJ81.css` 均存在。整个 Android 主资源目录前后各 45 个普通文件：删除一个旧脚本，新增一个新脚本，替换一个 HTML，另 43 个逐项同路径同哈希（包括 CSS 及 WebChat 以外的全部 42 个）。未打入测试夹具、源映射或多余脚本。

## 离线复核

使用已安装的锁定依赖，Node 24.24.0、TypeScript 5.9.2、Vite 7.1.7。在独立构建副本的仓库根目录运行，两个输出目录用于本次构建：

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
node --check app/src/main/assets/webchat/assets/index-BeM4f7I9.js
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist
diff -r app/src/main/assets/webchat webchat/dist
```

- 两次生产构建各转换 42 个模块，输出 3 文件，逐字节相同。同步前，旧 Android 目录与新 dist 比对在 `index.html` 失败。同步后，两个 dist 和 Android 目录完全一致。新脚本包含三种停止回执、发送待确认与原有断线提示。
- 同步后 109/109 项测试通过，0 失败、0 跳过；工程和契约类型检查、新 JS 语法检查及[只读校验器](scripts/verifyAndroidAssets.mjs)均通过。
- 分别把前后版本的 `assets/webchat/` 三文件以 APK 布局存成合成 ZIP。旧 ZIP 对旧资源通过，新 ZIP 对新资源和 dist 同时通过。旧 ZIP 对新资源在 `APK content differs: index.html` 处失败，证明即使 HTML 字节数相同也能排除旧版本。

**不是实际 APK 验收。** 云端构建完成后，须在与 APK 对应的源码和构建输出上另跑 `node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist --apk "$APK_PATH"`。合成 ZIP 不能证明应用编译、签名、安装、局域网连接或平板行为；此变化也不提供持久任务查询、重放或幂等执行。
