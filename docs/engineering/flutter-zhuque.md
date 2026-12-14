# 天玄 · 朱雀：Flutter 表现层与现有 Kotlin 引擎

以 0.47.0 / 0fc417597acc68fe6642de0ad9d403e82de5a760 为基线。只替换界面，Room、Kotlin Agent、PRoot、权限和现有用户执行入口由 Android 宿主管理。并存预览和正式版数据分开，不隐式迁移或接管正式版 OAuth。Flutter 不持有凭据或绝对路径，不新增任意命令或权限通道。

## 本地预览构建

使用 Flutter 3.50.3 / Dart 3.14.3 和原工程 Gradle 工具链。先生成 ARM64 Flutter release AAR，再装进独立 debug 预览：

```sh
(cd flutter_frontend && flutter pub get --enforce-lockfile \
  && flutter build aar --no-debug --no-profile --target-platform android-arm64)
./gradlew -Ptianxuan.flutterFrontend=true -Ptianxuan.workbenchPreview=true :app:assembleDebug
```

安装前核对包名 top.wkbin.tianxuan.flutterpreview。普通构建不读 Flutter Maven。宿主中从原工作台显式新增/导入项目，再从 Flutter 同一存储打开。文件与 Git 都按同一项目授权。

## 验收

1. 实包冷启动、打开真实项目、保存并重开、查看同项目 Git 变化；无真实回执不算交付。
2. 窄 360×800、412×915，宽 1280×800、1600×1000，实测拖拽、键盘、旋转和独立滚动。
3. 已接 Kotlin 只读能力、原工作台回退、未接窗格分别标记。静态对照不算模型联网、PTY 执行、WebView 或正式迁移已验。
4. 记录实际 APK 体积与帧时间；debug 预览与 0.47 正式包不是同等性能基线。

## 朱雀轻量预览：只处理引擎符号

轻量预览是单独安装的 Android 调试包，包名 `top.wkbin.tianxuan.flutterpreview.lite`，桌面名称「天玄 · 朱雀轻量预览」。无需卸载旧版；它不会沿用正式版或 V3 的应用私有数据、授权和登录状态。包内继续使用 Flutter **release AOT**，宿主仍为 **debug**，不是正式版的覆盖更新。独立调试签名不能用于覆盖安装已有的其他签名版本。

沿用上面 ARM64 AAR 的产出，指定 LLVM 的实际绝对路径。V3 使用 Flutter 引擎 `95122026668d749d712dbdb069255e7385e5029f`，本次对照工具为 Debian LLVM 19.1.7。构建时使用隔离的 Android 用户目录，勿传正式签名参数：

```sh
export ANDROID_USER_HOME="$(mktemp -d)"
./gradlew --max-workers=1 \
  -Ptianxuan.workbenchPreview=true -Ptianxuan.flutterFrontend=true \
  -Ptianxuan.flutterLite=true -Ptianxuan.llvmStrip=/usr/lib/llvm-19/bin/llvm-strip \
  :app:assembleDebug
```

只有上述轻量开关生效时，Gradle 才从该 AAR 依赖图解析原版 ARM64 引擎 JAR，将其中的 `libflutter.so` 复制到任务临时目录，执行 `--strip-unneeded` 并通过 AGP 生成源目录供打包。不会在 SDK 或 Gradle 缓存里改写原件，也不动 Dart AOT、PTY、PRoot、WebView、原生工作台或其他业务代码。排查引擎原生堆栈时需取回匹配 Build ID 的未裁剪原件。此路径不启用 R8 或资源裁剪。

验收时用 `apksigner verify --verbose --print-certs`、`aapt2 dump badging` 和 `zipalign -c -P 16 4` 核对独立签名、包名及 ZIP 对齐；拿同一 AAR 的完整预览逐项比对解压后内容。除应用标识、标签、对应资源包头和引擎符号之外，逐项复核其余差异。核对引擎 Build ID、动态符号、装载段及重定位；真实冷启动、横竖屏和各模块交互仍须在 ARM64 设备上验证。
