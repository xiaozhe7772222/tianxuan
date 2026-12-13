# 环境丢失后：先找回哪些文件

对象是 0.1.8+9（`01c9836255dc7016536610d9461b1493531b4196`）。**只读核对，不是安装程序。** 下面三个问题相互独立：小归档是否原件、实装工具是否与归档相符、依赖镜像是否回到当时的缺件边界。任何一项通过都不代表有 APK。原来在该源码上通过的 342 项测试没有在这里重跑。

## 没有 SDK，也能核小归档

Linux，Python 3.11+ 标准库。从本目录执行。相邻 [recover-arm64](../recover-arm64/) 原样保留。REWRITE 取完整的 `rewrite` 目录；若本工具已在其原位，可省略 `--rewrite "$REWRITE"`。

```sh
python3 -I -B test_verify.py
python3 -I -B verify.py capsule --rewrite "$REWRITE" --checkpoint "$CHECKPOINT"
```

CHECKPOINT 是单独保管的 `tianxuan-0.1.8-arm64-aot-intermediate.tar.gz`，3,559,587 字节，SHA-256 `5a96bb20e484454a9b29b34b85e4c4df4094017abecd0e9eee837e1c3f5202fb`。文件名不作信任依据。核整包后，仅内存检查 16 个目录、README、内层 SHA256SUMS 和 11 项有效载荷；不落盘解包。内层清单必须与 [Git 回执](../../build-attempts/ide-preview-01c9836/staged-inputs.sha256) 逐字节相同，再逐件核摘要及两份 ELF 对齐。所需最小旁证是该回执目录的 RECEIPTS.sha256、staged-inputs.sha256 和 attempt.json 及固定的相邻 offline.py。

| 可恢复的原件 | 含义和限制 |
|---|---|
| `aot/arm64-v8a/app.so` | 7,270,496 字节，Dart AOT 输出，尚未由 Android 构建剥离。 |
| `aot/flutter_assets/` 的八项 | AssetManifest.bin、FontManifest.json、NOTICES.Z、NativeAssetsManifest.json、MaterialIcons-Regular.otf、两处 ink_sparkle.frag、stretch_effect.frag，路径按上述外部清单。 |
| `aot/.last_build_id` | 同次构建的 32 字节标记。不要因文件名以点开头而丢弃，也不能据此认定构建成功。 |
| `tablet_app/android/app/src/main/jniLibs/arm64-v8a/libtianxuan_android_bridge.so` | 442,424 字节，旧 Rust 桥原件。没有后续新增的内置自检入口。 |

有效载荷合计 9,521,504 字节。仅供复核这一提交及同一输入组合；新 UI、Rust、版本、包身份或引擎有变，都应重新冻结和验证对应源与构建输入，不能把它当新候选。**没有** libflutter.so、Android 编译输出、工具链、源码、原始运行日志、Maven 镜像、签名材料或设备证明。不能替代 `verify-run` 所需的完整运行目录。

## 恢复安装位置，不猜旧绝对路径

从 [12 个归档摘要及版本](../../build-attempts/ide-preview-01c9836/pins.json) 的 archiveSha256 和 recoveryArchiveSha256 分别取 7 和 5 项。按 [install-map.tsv](install-map.tsv) 一行一个归档，对照 [layout.json](../recover-arm64/layout.json) 的别名；最终目录是 `SDK / alias对应路径 / directory`。只将归档内 prefix 之后的相对名对应到该目录，点号表示不增加层级。表是复核规则，不是自动安装或许可授权。

- archives → `toolchain-fetch/`：12 份原始归档保持原名，另备 `repository2-3.xml` 供 SDK 元数据验证和 `pub/*.tar.gz` 供包缓存核验。
- flutter → `tools/flutter/`，解开外层 flutter/ 后不要再套一层。Flutter 3.50.3，Dart 3.14.3。已归档的 Git 元数据不作为安装有效载荷。唯一另验的实装文件为 `packages/flutter_tools/.dart_tool/package_config.json`，须绑定当前绝对目录，不能搬用旧机绝对路径。
- pub → `pub-cache/`。Flutter 工具锁的 101 项与应用锁的 27 项共享 15 项，合计 113 个 hosted 名称/版本；从锁文件拿摘要。原包、`hosted-hashes/pub.dev/<名称>-<版本>.sha256` 与 `hosted/pub.dev/<名称>-<版本>/` 逐件对应。工具配置有 101 处 hosted 绑定及 4 处本地绑定。主机变更后若配置陈旧，停止；需另行在隔离环境按原锁离线重绑。校验器只将两处根路径规范化后核配置整体，不写缓存。
- rust → `tools/rust-1.85.1/`。Rustc、Cargo、x86_64 Linux 标准库、aarch64-linux-android 标准库四者共用同一安装前缀。依据各自组件目录的 manifest.in 验安装文件，不能直接复制四个安装器顶层。Rustfmt、Clippy 和安装器日志不是这四份输入。原桥只用本地 agent-core；不能据此假定新版没有额外库。
- android → `android-sdk/`。平台去掉 android-37.1/；Build Tools 36、37 的归档外层实际是 android-16/、android-37.0/，装入 build-tools/36.0.0、37.0.0。CMake 3.22.1 归档**没有**外层，必须保留 bin 等子目录。NDK 安装到 ndk/30.0.15729638，保留内部 37 个相对链接。四份 package.xml 须另备，[新旧摘要](../../build-attempts/ide-preview-01c9836/xml-report.json) 不混用：36 旧摘要相同，另外三份核新摘要及官方字段，不等同于已取回旧 XML。没有自动接受许可。
- jdk → `tools/jdk21/`，Temurin 21.0.13.1+2；gradle → `tools/gradle-9.5.0/`。只比对文件，不执行 JDK、Gradle 或归档里的脚本。
- maven → `maven-mirror/{google,central,plugin,flutter}/`，保留每个仓库的相对路径，不能以文件名或大小配对。没有下载器，不使用代理或替代来源。
- SDK 外的主机要求另验，例如 Node 24.24.0、本地 Git 对象、可用的仅回环网络隔离。这些不在 12 份安装映射中。本工具不判断其运行可用性。

## 分开核实安装和依赖缺口

先按 [原工具](../recover-arm64/README.zh-CN.md) 准备含 src、source.sha256、input-check.json 的洁净 SOURCE，不要传已有生成文件的构建目录。安装与镜像复核需同样的四套回执。SDK 是包含上述目录的根；需要别名覆盖时可沿用原工具的 `--layout "$MAP"`。

```sh
python3 -I -B verify.py installed --rewrite "$REWRITE" --sdk "$SDK" --source "$SOURCE"
python3 -I -B verify.py boundary --rewrite "$REWRITE" --sdk "$SDK" --source "$SOURCE"
# 合并命令，与本次冻结结果逐字节对照
python3 -I -B verify.py all --rewrite "$REWRITE" --sdk "$SDK" --source "$SOURCE" --checkpoint "$CHECKPOINT" | diff -u local-audit.json -
```

- installed 复用原 SDK 校验并按归档**每个映射成员**核实实装字节、执行位有无、符号链接文字及目标是否在同树内。核对 43,887 个普通文件、244 个相对链接及上述 Pub 缓存的 13,476 个文件。不检查目录时间戳、所有者、ACL、安装器记录或 SDK 额外文件；不运行安装器，也不声称整个系统洁净。完整解码压缩数据需要时间，归档不落盘展开。
- boundary 复用原工具的 1,095 项 [镜像账本](../../build-evidence/ide-preview-a2a50c6/mirror.sha256.tsv) 实查，另与 [此前缺 374 项](../recover-arm64/missing-018.tsv) **按路径和完整记录**比较。十项 [同字节复用](../../build-attempts/ide-preview-01c9836/maven-reuse.tsv) 还回查原 Gradle ZIP 成员。以 recovered、newlyMissing 区分后来补回与再次丢失，不接受缺项总数相同但对象偷换。
- [本机实测](local-audit.json)：Google 363、Central 350、Plugin 4、Flutter 4 共 721 项一致。Central 还缺 374 项、196,779,469 字节，其中 33 项涉及直接声明线索，341 项尚未由该层证明必需。不是已解析的依赖闭包，不得据此跳过缺件或推算离 APK 还有多少。
- 退出 0 仅表示请求的复核通过，**缺 374 项的原快照也会返回 0**。退出 2 表示命令参数错误或有结构化结果且缺件集合发生变化（即使全部补齐也属变化）。退出 1 为证据/校验失败；若核心 POM 等丢失导致无法分类，停止而不虚构差异。脚本不读取密钥，不改 SDK，不运行 Flutter、Gradle、签名或设备命令。
