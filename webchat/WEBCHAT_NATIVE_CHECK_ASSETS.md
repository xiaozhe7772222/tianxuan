# 同步 Android 内置 WebChat 的原生核对指引

延续 [e5fc993 资源](WEBCHAT_RECEIPT_ASSETS.md)，以[只读核对指引](WEBCHAT_NATIVE_CHECK.md)的生产输入重新构建。v0.46.0 [静态处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196)仍读取同一 `webchat/` 目录。本步仅更新内置资源和本记录，不改宿主、权限、依赖、签名或工作流。

## 同步内容

相对 `app/src/main/assets/webchat/`，散列均按原始字节计算。**同时移出旧 JS 与旧 CSS**。前版文档中的文件名仅适用于其对应提交。

| 操作 | 路径 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 替换前 | `index.html` | 742 | `e0d88f49eeba9a91f7b2dedb42430ff1aea99fa663ed20159a0bf89a17a67db9` |
| 替换后 | `index.html` | 742 | `00f011b555c2b4eda39e5d0993041c4674a5f1159a0c0c650f925ee501bb34cd` |
| 删除 | `assets/index-BeM4f7I9.js` | 237027 | `57665d5fc7b1adadf96c5e96e0cf221d58e381d9dbf66e81148ea5b6d305920b` |
| 新增 | `assets/index-CJf10hWW.js` | 238293 | `7cd027200e606da0cdadbf41bae7cd82acf8a515758b05ae661db34db75fecd1` |
| 删除 | `assets/index-Dv6xYJ81.css` | 33526 | `8cdfe1bac75486b30f174f2c0a66b4e00a57adb41504ee50a55039beefd0f776` |
| 新增 | `assets/index-AjQee2NU.css` | 33911 | `fad3e5c414d28a1c500e577a274a8e5c1a6e1539751bc2faccf0f64bafba321c` |

HTML 仅两个文件名变化。相对引用 `./assets/index-CJf10hWW.js`、`./assets/index-AjQee2NU.css` 都能解析。Android 主资源目录前后均为 45 个普通文件；除 WebChat 以外的 42 个全部逐路径、逐 SHA-256 相同。最终三文件共 272946 字节，没有旧脚本、额外样式或源映射。

## 离线复核

使用已安装的冻结依赖，Node 24.24.0、TypeScript 5.9.2、Vite 7.1.7。在独立仓库副本根目录运行：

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
node --check app/src/main/assets/webchat/assets/index-CJf10hWW.js
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist
diff -r app/src/main/assets/webchat webchat/dist
```

- 两次独立生产构建各转换 42 个模块，输出三文件完全一致。同步前，旧资产与新 dist 在 `index.html` 处被拒；同步后，Android 资源与两个输出目录逐字节一致。新脚本含原生核对说明、浏览器本地时间及既有回执和断线提示；新样式含核对说明、高度限制和时间标签规则。
- 同步后 113/113 测试通过，0 失败、0 跳过。工程和契约类型检查、JS 语法和[资源校验](scripts/verifyAndroidAssets.mjs)均通过。
- 将前后各三文件分别按 `assets/webchat/` 布局放入合成 ZIP。旧 ZIP 对旧版通过；新版 ZIP 对新资源与 dist 同时通过。旧 ZIP 对新版以 `APK content differs: index.html` 被拒，说明同尺寸的旧 HTML 不能顶替新版本。

**边界：** 上述 ZIP 只验证资源布局，不是 Android 应用。真实 APK 需在匹配检出和构建产物上另跑 `node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist --apk "$APK_PATH"`。本步未做浏览器、签名、安装、联网或平板验收；指引不提供持久任务状态，也不会改变任务或自行解锁。
