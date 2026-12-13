# 同步 Android 内置 WebChat 的根项目误选保护

基于 [878b6f1 工作区读写资源](WEBCHAT_WORKSPACE_EDITOR_ASSETS.md)，本次构建纳入[根项目核对](WEBCHAT_WORKSPACE_ROOTS.md)。仅调整 [v0.46.0 静态处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196)使用的三件资源及本记录；未改宿主、权限、依赖、工作流或签名。

## 同步内容

相对 `app/src/main/assets/webchat/`，SHA-256 均按原始字节计算。**同时移除旧脚本与旧样式**，新入口只引用新文件。

| 操作 | 路径 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 替换前 | `index.html` | 742 | `c625d267b0387f9ae48d93c0e0188b091457e38e4d96061fd406aa44f605cc34` |
| 替换后 | `index.html` | 742 | `b5d780f1c11527ec753b3fe6012a8b8a2c73bd5d3b4e1daf70754b7d622cda10` |
| 删除 | `assets/index-D7ql79a3.js` | 241688 | `e98da70cbfdc215f94510873176a4e2df7c87c15b80ba62b315960b4940d3191` |
| 新增 | `assets/index-DqqdevOE.js` | 243713 | `70b8f765331da1641970987cdeb64e9caca0435d1d31bce5736b7791bc37b584` |
| 删除 | `assets/index-BRYDxUhn.css` | 34384 | `5d89d151cafd11e63f79f329a25a7dcf468ec3172726eb3f5e71fc82e394f0ad` |
| 新增 | `assets/index-Bl_yqOA6.css` | 34656 | `fed6b709d4fa3a8b8d09ff8ebcd2d9b71874cab173340e8de15eedea78002686` |

HTML 仅两处文件名变更；`./assets/index-DqqdevOE.js`、`./assets/index-Bl_yqOA6.css` 均能解析。三个新文件共 279111 字节。前后 Android 主资源各 45 个普通文件，WebChat 以外的 42 个逐路径及 SHA-256 相同。

## 离线复核

独立副本、冻结依赖，Node 24.24.0、TypeScript 5.9.2、Vite 7.1.7。仓库根目录：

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
node --check app/src/main/assets/webchat/assets/index-DqqdevOE.js
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist
diff -r app/src/main/assets/webchat webchat/dist
```

- 两次 Vite 构建各转换 44 个模块，输出逐字节一致。同步前旧资源对新 dist 不匹配；同步后 Android、dist-a 和 dist 三者一致。脚本中含别名、多级目录、共享存储、保留入口、重复与异常根列表提示，样式中含不可选条目规则。此前读取、保存、容量及失联核对提示仍在。
- 同步后全量 149/149 项通过，0 失败、0 跳过；工程、契约类型检查、脚本语法和[资源校验](scripts/verifyAndroidAssets.mjs)通过。
- 合成新旧两份 `assets/webchat/` 三文件 ZIP，分别对本版通过。新版同时对 dist 和新 ZIP 通过，交叉对旧 ZIP 正确拒绝，报告 `APK content differs: index.html`。

合成 ZIP 只验证文件位置和字节，不是 APK，不能证明实际发行包已包含 WebChat、签名正确或平板行为。取得实际构建物后，使用对应版本的源码和 dist，另跑 `node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist --apk "$APK_PATH"`。
