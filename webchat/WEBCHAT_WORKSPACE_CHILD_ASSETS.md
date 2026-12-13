# 同步 Android 内置 WebChat 的子条目原值核对

基于 [dbcc5c8 根项目资源](WEBCHAT_WORKSPACE_ROOT_ASSETS.md)，本次构建纳入[子目录、子项名称和路径核对](WEBCHAT_WORKSPACE_CHILDREN.md)。仅调整 [v0.46.0 静态处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196)使用的三件资源及本记录；未改宿主、权限、依赖、工作流或签名。

## 同步内容

相对 `app/src/main/assets/webchat/`，SHA-256 均按原始字节计算。**同时移除旧脚本与旧样式**，新入口只引用新文件。

| 操作 | 路径 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 替换前 | `index.html` | 742 | `b5d780f1c11527ec753b3fe6012a8b8a2c73bd5d3b4e1daf70754b7d622cda10` |
| 替换后 | `index.html` | 742 | `b10ed2fb5ad942922eaefe959b7806e741b124f54d2b1ff6c34f0a31e51ba3e8` |
| 删除 | `assets/index-DqqdevOE.js` | 243713 | `70b8f765331da1641970987cdeb64e9caca0435d1d31bce5736b7791bc37b584` |
| 新增 | `assets/index-DVuWl8fh.js` | 244938 | `f73764a1961f03cfbfd2bbdcb17df9373446c66abec067c9bde0fac4e2d3be2f` |
| 删除 | `assets/index-Bl_yqOA6.css` | 34656 | `fed6b709d4fa3a8b8d09ff8ebcd2d9b71874cab173340e8de15eedea78002686` |
| 新增 | `assets/index-CVpL7kL5.css` | 34647 | `da1ab52ddfe490a642fc881055e3b74686e7647420f8a226370bf7b274cc1ff3` |

HTML 仅两处文件名变更；`./assets/index-DVuWl8fh.js`、`./assets/index-CVpL7kL5.css` 均能解析。三个新文件共 280327 字节。前后 Android 主资源各 45 个普通文件，WebChat 以外的 42 个逐路径及 SHA-256 相同。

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
node --check app/src/main/assets/webchat/assets/index-DVuWl8fh.js
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist
diff -r app/src/main/assets/webchat webchat/dist
```

- 两次 Vite 构建各转换 45 个模块，输出逐字节一致。同步前旧资源对新 dist 不匹配；同步后 Android、dist-a 和 dist 三者一致。脚本中含末尾空白、反斜杠、路径不符、重复、异常条目与异常目录提示。压缩后标签、路径按钮、编辑器路径均保留 `white-space:pre`。此前根项目、读取、保存、容量及失联核对提示仍在。
- 同步后全量 163/163 项通过，0 失败、0 跳过；工程、契约类型检查、脚本语法和[资源校验](scripts/verifyAndroidAssets.mjs)通过。
- 合成新旧两份 `assets/webchat/` 三文件 ZIP，分别对本版通过。新版同时对 dist 和新 ZIP 通过，交叉对旧 ZIP 正确拒绝，报告 `APK content differs: index.html`。

合成 ZIP 只验证文件位置和字节，不是 APK，不能证明实际发行包已包含 WebChat、签名正确或平板行为。取得实际构建物后，使用对应版本的源码和 dist，另跑 `node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist --apk "$APK_PATH"`。
