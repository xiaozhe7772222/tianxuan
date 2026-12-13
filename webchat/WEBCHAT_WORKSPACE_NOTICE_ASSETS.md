# 同步 WebChat 同路径通知的读取与覆盖保护

在[前版编码保护资源](WEBCHAT_WORKSPACE_UTF16_ASSETS.md)上同步[在途读取失效](WEBCHAT_WORKSPACE_READ_NOTICE.md)和[覆盖确认](WEBCHAT_WORKSPACE_OVERWRITE_NOTICE.md)。只更新 [v0.46.0 静态入口](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196)使用的 HTML、脚本及本记录。没有改变 CSS、宿主、请求格式、外部依赖或权限。

## 文件变化

相对于 `app/src/main/assets/webchat/`，按原始字节计算：

| 操作 | 路径 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 替换前 | `index.html` | 742 | `c8796ef402779197066d6dd41e4bd6e6d018ea52cf657d8b2bd16e845bbd38d4` |
| 替换后 | `index.html` | 742 | `8059e35f86db916ffd78059e07e59d2426bc37d4c8badaecb96903833f7b03c8` |
| 删除 | `assets/index-5LpsKW5e.js` | 247384 | `c79c8be95fd7848f26c28bee83b0a0fb4b4d3aef6dc41388bf1603aed0028992` |
| 新增 | `assets/index-C0uLJRf2.js` | 248035 | `a9f4ed66d2a6a59ec2280f044da478912f381bb73d0617772ba76c626cb20bfd` |
| 保留 | `assets/index-CVpL7kL5.css` | 34647 | `da1ab52ddfe490a642fc881055e3b74686e7647420f8a226370bf7b274cc1ff3` |

HTML 只替换脚本名，`./assets/index-C0uLJRf2.js` 与 `./assets/index-CVpL7kL5.css` 两项都能解析。旧脚本不保留，三文件共 283424 字节。前后 Android 主资源各 45 个普通文件，43 个路径和字节不变，包括这份 CSS 和 42 个非 WebChat 文件。

## 离线复核

在具备冻结依赖的独立副本中执行，Node 24.24.0、TypeScript 5.9.2、Vite 7.1.7：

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
node --check app/src/main/assets/webchat/assets/index-C0uLJRf2.js
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist
diff -r app/src/main/assets/webchat webchat/dist
```

- 两次 Vite 各转换 46 个模块，输出逐字节相同。旧资源对新 dist 检查失败于 index.html，同步后 Android 目录、dist-a、dist 逐字节一致。全量 218/218、零跳过，两个类型检查、脚本语法和[资源校验](scripts/verifyAndroidAssets.mjs)通过。
- 新旧三文件合成 ZIP 分别匹配对应版本；新目录同时对新 ZIP 与 dist 通过，传入旧 ZIP 时报告 `APK content differs: index.html`。模拟 ZIP 不能证明 APK 构建、签名或设备状态。
- 额外核对上述 SHA-256 后，从本版脚本单独提取压缩处理函数，注入内存编辑器、确认、目录和文件请求替身。6 个场景通过：精确通知阻止在途读取替换旧稿、相似路径不干扰、确认后同内容重复通知失效、跨项目确认后首个通知失效、在途回声、回执后迟到回声。后两者不改变已发请求的结果，只影响下一次覆盖决定。
- 压缩后的正文检查与源 TypeScript 对[原有 2,094 个合成封套](WEBCHAT_WORKSPACE_UTF16_PROBE.md)逐项一致。本次产物的隔离函数实验是附加检查，不代替实际浏览器、事件传输或宿主并发测试，也不是新的版本承诺。

取得真实 APK 后，仍须在匹配该构建的源码与 dist 下另行执行 `node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist --apk "$APK_PATH"`。
