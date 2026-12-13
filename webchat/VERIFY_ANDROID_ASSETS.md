# 用 Node 离线核验 WebChat 资源

[上一检查点](WEBCHAT_ANDROID_ASSETS.md) 同步了 Android 内置资源。现在增加[只读脚本](scripts/verifyAndroidAssets.mjs)和[测试](tests/androidAssets.test.ts)，不修改网页源码、构建输入、内置资产或 Android 配置。基准为 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 及本分支的 React 接线和静态资源提交。

## 复核方式

在含有 `app/` 和 `webchat/` 的仓库根目录使用 Node 24.24.0。校验脚本及其 10 项独立测试只用 Node 内置模块，不要求 pnpm、Android SDK 或第三方解压工具。

```sh
node --check webchat/scripts/verifyAndroidAssets.mjs
node --experimental-strip-types --test webchat/tests/androidAssets.test.ts
# 有同版本 Vite 构建产物时：
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist
# 有本分支云端生成的 APK 时：
node webchat/scripts/verifyAndroidAssets.mjs --apk "$APK_PATH"
# 两者都有时可作三方比较：
node webchat/scripts/verifyAndroidAssets.mjs --dist webchat/dist --apk "$APK_PATH"
```

- 校验基准是 `app/src/main/assets/webchat/`。脚本只接受当前 Vite 的两个固定格式标签：相对路径的 JS 模块和样式表。必须恰有 HTML、JS 和 CSS，文件非空，不能残留旧脚本。它不是通用 HTML 解析器；若以后有分包、额外资源或标签格式变更，需要评审并更新此约束。
- `--dist` 检查路径集合和原始字节，`--apk` 只读 ZIP 中的 `assets/webchat/`。按中央目录和本地头核对路径、偏移、长度、内容及中央目录 CRC；禁止重复条目，限制解压输出，不将文件解出到磁盘。接受 ZIP32 的 Stored 和 Deflate，不支持 ZIP64、分卷、加密条目和其他压缩方法。压缩长度不得超过基准文件长度加 64 KiB。
- 通过后逐文件列出 SHA-256、字节数和相对路径；失败时返回非零状态。参考摘要见[同步记录](WEBCHAT_ANDROID_ASSETS.md)。脚本检查的是 WebChat 包内资产一致性，不校验 APK 签名、包名、权限或其他目录，也不代替真机运行。

## 此次实际结果

- 单独运行新测试 10/10 通过；带原依赖运行 `(cd webchat && corepack pnpm test)` 共 34 项通过，0 失败、0 跳过。新测试由 Node 去除类型后执行，不将脚本和测试算入 Vite 项目的 `tsc` 覆盖。此次没有修改构建输入，沿用上次已验证输出。
- `--dist` 对照独立构建的三个文件全部一致。传入原版静态目录时在入口 HTML 处拒绝；不提供选项也按预期失败。
- ZIP 测试使用内存构造的未压缩及 Deflate 数据，分别涵盖有无数据描述符、中央目录前留空和注释；缺失、重复、额外、等长篡改、错误 CRC、偏移或本地名称、截断、分卷、ZIP64 标记和不支持的压缩方法均被拒绝。另用合成 ZIP 验证 `--apk` 和双参数命令的文件读取路径。

尚无真实 APK 验收结果。合成 ZIP 不包含真实 Android 签名或设备运行环境。脚本不会启动 WebChat 服务、请求网络、安装应用或进入任何容器。
