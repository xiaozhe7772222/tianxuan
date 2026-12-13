# 将工作区保存容量提示同步到 Android 内置 WebChat

基于 [cf7ceda 内置页面](WEBCHAT_NATIVE_CHECK_ASSETS.md)和[工作区保存前预检](WEBCHAT_WORKSPACE_BUDGET.md)。只同步 [v0.46.0 静态处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196)读取的三文件与本记录。宿主 API、通用请求编码、权限、构建依赖和签名设置未改。

## 同步清单

相对于 `app/src/main/assets/webchat/`，SHA-256 按原始字节计算。**删除前版 JS 和 CSS，不能将两版脚本或样式同时打包。**

| 操作 | 路径 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 替换前 | `index.html` | 742 | `00f011b555c2b4eda39e5d0993041c4674a5f1159a0c0c650f925ee501bb34cd` |
| 替换后 | `index.html` | 742 | `e58b02cd2a4e9f82d3282265fafdeb1c758f7e78df3a3e8435cc4ac8117f660c` |
| 删除 | `assets/index-CJf10hWW.js` | 238293 | `7cd027200e606da0cdadbf41bae7cd82acf8a515758b05ae661db34db75fecd1` |
| 新增 | `assets/index-GHbsQr7m.js` | 239602 | `b1d09efc47ad342a683d6beef6bf04e1fdfa58f62ce6a599edbd21544c851086` |
| 删除 | `assets/index-AjQee2NU.css` | 33911 | `fad3e5c414d28a1c500e577a274a8e5c1a6e1539751bc2faccf0f64bafba321c` |
| 新增 | `assets/index-BEfDNidN.css` | 34169 | `8d1ca8e347483f2eb3fc2213b754556c818ba903158d1191963ff5e5c2b5b44b` |

两份 HTML 除资源名外完全相同。相对路径 `./assets/index-GHbsQr7m.js` 和 `./assets/index-BEfDNidN.css` 都能解析。新三文件共 274513 字节。Android 主资源树前后均有 45 个普通文件，非 WebChat 的 42 个逐路径和 SHA-256 全部相同。

## 离线复核

在独立副本根目录使用原冻结依赖，Node 24.24.0、TypeScript 5.9.2、Vite 7.1.7：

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
node --check app/src/main/assets/webchat/assets/index-GHbsQr7m.js
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist
diff -r app/src/main/assets/webchat webchat/dist
```

- 两次生产构建各转换 43 个模块，包含独立的工作区 PUT 预检，输出逐字节一致。同步前旧 Android 资源与新构建对比在 `index.html` 失败；同步后与两份构建完全相同。确认 JS 含请求体超额、未知大小、保留草稿和 UTF-16 提示，CSS 含容量区域规则，先前的原生核对、断线与停止/发送文案仍保留。
- 同步后重跑 120/120，0 失败、0 跳过，工程与契约类型检查、JS 语法和[资源校验](scripts/verifyAndroidAssets.mjs)均通过。
- 新旧两版各按 `assets/webchat/` 布局构造合成 ZIP，各自对本版通过。新版同时核对 dist 和合成 ZIP 通过；旧 ZIP 对新版以 `APK content differs: index.html` 被拒，排除了只看文件长度的假阳性。

合成 ZIP 只验证布局和字节。未构建、安装、签名或验收真实 APK，也未访问平板或真实文件服务。实际 APK 应使用同一检出对应的 dist，再执行 `node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist --apk "$APK_PATH"`。静态资源核验不代表宿主保存成功，不解决在途读写竞争问题。
