# 同步 WebChat 工作区正文编码保护

基于[前版资源](WEBCHAT_WORKSPACE_DISCARD_ASSETS.md)同步[保存前检查](WEBCHAT_WORKSPACE_UTF16_GUARD.md)。只更新 [v0.46.0 静态处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196)使用的 HTML 和脚本及本文档；不改 CSS、宿主、依赖、权限或工作流。

## 文件变化

相对于 `app/src/main/assets/webchat/`，按原始字节计算：

| 操作 | 路径 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 替换前 | `index.html` | 742 | `2e642b59243cf7038e6f96f2f27c0ad94846a512b7b38303455cfedccbadc49a` |
| 替换后 | `index.html` | 742 | `c8796ef402779197066d6dd41e4bd6e6d018ea52cf657d8b2bd16e845bbd38d4` |
| 删除 | `assets/index-BND2r9nF.js` | 247022 | `88f6a7afaba74c7719af72e2d2bf8071e41cec6849456a8c24812e2265fecf61` |
| 新增 | `assets/index-5LpsKW5e.js` | 247384 | `c79c8be95fd7848f26c28bee83b0a0fb4b4d3aef6dc41388bf1603aed0028992` |
| 保留 | `assets/index-CVpL7kL5.css` | 34647 | `da1ab52ddfe490a642fc881055e3b74686e7647420f8a226370bf7b274cc1ff3` |

HTML 仅脚本文件名变化。两个同目录引用 `./assets/index-5LpsKW5e.js` 与 `./assets/index-CVpL7kL5.css` 均可解析；旧脚本不再保留。三个文件共 282773 字节。前后 Android 主资源各 45 个普通文件，其中 43 个路径和字节一致，包括 CSS 及 42 个非 WebChat 文件。

## 离线核验

使用 Node 24.24.0、TypeScript 5.9.2、Vite 7.1.7 与冻结依赖，在隔离副本的仓库根目录执行：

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
node --check app/src/main/assets/webchat/assets/index-5LpsKW5e.js
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist
diff -r app/src/main/assets/webchat webchat/dist
```

- 两次 Vite 各转换 46 个模块，产物逐字节相同。同步前对新 dist 检查失败于 index.html；同步后 Android 目录与 dist-a、dist 一致。新提示、原有草稿/失配保护和待核验任务提示都在脚本中，脚本语法、两项类型检查通过，全部测试 201/201、零跳过。
- 在确认本表脚本摘要后，另从本次产物中单独提取容量常量与压缩后的纯检查函数，不运行网页或外部服务。用[旧版写码实验的 2,094 个合成封套](WEBCHAT_WORKSPACE_UTF16_PROBE.md)逐一对照：产物与 TypeScript 结果一致，封套不改写、正文位置和两个计数一致；在该组容量合规的输入中，2,073 项有损样例均被阻止，21 项无损样例均获准。此处只检查保存资格，不触发 PUT。
- 新旧合成的三文件 ZIP 分别通过各自版本的[校验器](scripts/verifyAndroidAssets.mjs)。新版本与 dist 和新 ZIP 同时匹配，交叉传入旧 ZIP 报 `APK content differs: index.html`。这不是构建、签名或平板实测。取得真实 APK 后，需在与其构建来源一致的源码和 dist 下另行运行 `node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist --apk "$APK_PATH"`。
