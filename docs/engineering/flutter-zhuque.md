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
