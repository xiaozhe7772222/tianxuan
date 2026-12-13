# 同步 Android 内置 WebChat 的工作区读写保护

基于 [e416b6c 容量预检资源](WEBCHAT_WORKSPACE_BUDGET_ASSETS.md)，本次构建纳入[读取顺序与手动切换](WEBCHAT_WORKSPACE_READS.md)和[保存回执与本页防重](WEBCHAT_WORKSPACE_SAVES.md)。仅更新 [v0.46.0 静态处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196)使用的三个文件及本记录，未改宿主、权限、依赖、工作流或签名。

## 同步内容

相对 `app/src/main/assets/webchat/`，SHA-256 均按原始字节计算。**两份旧资源必须同时退出目录**，避免旧脚本或旧样式意外留在 APK 中。

| 操作 | 路径 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 替换前 | `index.html` | 742 | `e58b02cd2a4e9f82d3282265fafdeb1c758f7e78df3a3e8435cc4ac8117f660c` |
| 替换后 | `index.html` | 742 | `c625d267b0387f9ae48d93c0e0188b091457e38e4d96061fd406aa44f605cc34` |
| 删除 | `assets/index-GHbsQr7m.js` | 239602 | `b1d09efc47ad342a683d6beef6bf04e1fdfa58f62ce6a599edbd21544c851086` |
| 新增 | `assets/index-D7ql79a3.js` | 241688 | `e98da70cbfdc215f94510873176a4e2df7c87c15b80ba62b315960b4940d3191` |
| 删除 | `assets/index-BEfDNidN.css` | 34169 | `8d1ca8e347483f2eb3fc2213b754556c818ba903158d1191963ff5e5c2b5b44b` |
| 新增 | `assets/index-BRYDxUhn.css` | 34384 | `5d89d151cafd11e63f79f329a25a7dcf468ec3172726eb3f5e71fc82e394f0ad` |

HTML 仅相对资源名不同；`./assets/index-D7ql79a3.js`、`./assets/index-BRYDxUhn.css` 均能解析。三文件共 276814 字节。前后 Android 主资源各 45 个普通文件，WebChat 之外的 42 个逐路径和 SHA-256 相同。

## 离线复核

独立副本、已有冻结依赖，Node 24.24.0、TypeScript 5.9.2、Vite 7.1.7。仓库根目录：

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
node --check app/src/main/assets/webchat/assets/index-D7ql79a3.js
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist
diff -r app/src/main/assets/webchat webchat/dist
```

- 两次 Vite 构建各转换 43 个模块，输出逐字节一致。同步前旧资源对新 dist 在 `index.html` 不匹配；同步后 Android、dist-a 和 dist 三者完全相同。新脚本包含读取错误、切换确认、保存中、上一版已保存及核对覆盖提示，样式含工作区结果与错误栏。容量提示、原生核对和任务回执提示均仍保留。
- 同步后 137/137 项测试通过，0 失败、0 跳过；工程、契约类型检查、JS 语法及[只读资源校验](scripts/verifyAndroidAssets.mjs)通过。
- 合成新旧两份 `assets/webchat/` 三文件 ZIP，各自与本版通过。新版对 dist 和新 ZIP 同时通过；新资源对旧 ZIP 在 `APK content differs: index.html` 处正确拒绝。

这不是 APK 或平板实测。合成 ZIP 仅核对布局与文件字节，不证明云端 APK 包含该页面、签名有效、设备可安装或真实文件已保存。取得实际 APK 后，使用与其构建一致的源码和 dist，另跑 `node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist --apk "$APK_PATH"`。
