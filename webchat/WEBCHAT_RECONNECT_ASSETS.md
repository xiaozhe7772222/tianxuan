# 同步断线修复后的 Android 内置 WebChat

基于 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)、[前版资产](https://github.com/xiaozhe7772222/tianxuan/commit/67a1446984cdc3f3142868d4ca03a21627ea0086)、[重连审计](https://github.com/xiaozhe7772222/tianxuan/commit/83e11d25b65ab493272ee915a222f1e599176d24) 和[客户端修复](WEBCHAT_RECONNECT.md)。本次只更新应用中被[静态处理器](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196)读取的三个文件及相关记录，未修改 Android 服务、权限、签名或构建工作流。

## 变更列表

文件名相对于 `app/src/main/assets/webchat/`；全部 SHA-256 取自原始字节。本次包含任务待确认提示的样式，**旧 JS 和旧 CSS 必须同时退出打包目录**。

| 操作 | 文件 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 替换前 | `index.html` | 742 | `2808fd6396da6f7de95daddc3223ef3b877d04579176dfc1cf77ca4145bd3a67` |
| 替换后 | `index.html` | 742 | `84d79156298fddc03de0767352121878d78ae794b92c9764a2845ffc592951ff` |
| 删除 | `assets/index-DeXg45G9.js` | 233697 | `34735e15fb075d07016d3becd2e10092cd99601317505c05f4d0c73e6e127ab3` |
| 新增 | `assets/index-BLwTASnJ.js` | 235617 | `c101181a43999c8b690f7e2c19d0b76f697a6dc60c4cb91f90bc97b0b378fa75` |
| 删除 | `assets/index-Y1f61e-E.css` | 33313 | `9c3d8fc54e1362ab7b7bd476b4b249a4221405368c13788e211269fefb12169d` |
| 新增 | `assets/index-Dv6xYJ81.css` | 33526 | `8cdfe1bac75486b30f174f2c0a66b4e00a57adb41504ee50a55039beefd0f776` |

前后 HTML 除两个资源名外完全相同。根页面的模块和样式引用分别是 `./assets/index-BLwTASnJ.js` 与 `./assets/index-Dv6xYJ81.css`，均存在且与同一次 Vite 输出逐字节相同。新脚本中包含待确认提示、失联时间标记、禁止缓存策略和已有的任务事件处理逻辑；新样式含 `.task-notice` 和 `.tool-message.status-unknown`。前后 app 主 assets 均有 45 个普通文件，除 WebChat 外的 42 个逐项相同。

## 离线复核

在含有已安装缓存依赖的仓库根目录运行：

```sh
(cd webchat && corepack pnpm test)
node --check app/src/main/assets/webchat/assets/index-BLwTASnJ.js
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist
diff -r app/src/main/assets/webchat webchat/dist
```

- 同步后的完整测试 48/48 通过，无失败或跳过；JS 语法检查及[只读校验器](VERIFY_ANDROID_ASSETS.md)均通过。生产构建及两次对照结果见[重连记录](WEBCHAT_RECONNECT.md)。
- 独立合成包含 `assets/webchat/` 的 ZIP，使用校验器同时读文件和 dist，三方逐字节相同；传入上一版的 ZIP 时，旧 HTML 在内容核对处被拒绝，即使它和新版一样都是 742 字节。
- 实际 APK 生成后，应在与 APK 构建一致的检出版本运行 `node webchat/scripts/verifyAndroidAssets.mjs --apk "$APK_PATH"`。合成 ZIP 不等于 Android 构建，此处未验证签名、安装、平板、局域网或真实断线。这批更新不属于先前的首个 APK 验收。

**仍有边界：** 同步资源不会给宿主新增任务状态接口或事件重放。断线期间漏掉终态的任务，若后续没有精确匹配的事件，当前网页会保留“状态待确认”，不会自动宣告完成或失败。
