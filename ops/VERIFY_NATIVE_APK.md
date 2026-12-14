# TianXuan：ARM64 APK 原生文件静态检查

这是**只读检查**，不解压到磁盘、不启动 APK、不加载原生代码、不联网。使用 Node.js 24（验证版本 24.24.0），无需安装 npm 依赖。从仓库根目录执行：

```sh
node --test ops/verify_native_apk.test.mjs
node ops/verify_native_apk.mjs TianXuan-v0.46.0-arm64.apk
node ops/verify_native_apk.mjs --profile aar --json repo/com/termux/terminal-emulator/0.118.0/terminal-emulator-0.118.0.aar
```

**旧版 APK 和上述 AAR 都应返回 1**：这两份输入均包含相同的 4 KiB 对齐版 `libtermux.so`。不是单元测试失败，也不能据此断定某台平板已发生崩溃。不要用 `|| true` 掩盖门禁错误。

## 三种检查范围

- 默认 `baseline`：面向完整单 APK。扫描 `lib/<ABI>/*.so`，拒绝非 ARM64 目标，同时要求本地 PRoot、PTY 和 Termux 使用的六个文件：`libproot.so`、`libproot-loader.so`、`libandroid-shmem.so`、`libtalloc.so`、`libpty_native.so`、`libtermux.so`。其他依赖库只要在包中也会逐个检查，不锁死第三方库的版本化文件名。
- `--profile arm64`：用于更换实现后的完整单 APK。仍拒绝空集合、非 ARM64 或任意不合规的原生库，但不预设旧版六个文件。用可重复的 `--require` 指定**构建实际承诺提供的全部库**；不可把该模式单独作为功能齐全的证明。
- `--profile aar`：定位某个依赖的来源，只检查 `jni/arm64-v8a/*.so`。AAR 的其他 ABI 可以在最终打包时过滤，不因其存在报错。没有 ARM64 库时返回 1。不能代替最终 APK 检查。

例如，保留旧版六项并额外要求 Flutter 的 release AOT 文件时：

```sh
node ops/verify_native_apk.mjs --require libflutter.so --require libapp.so candidate.apk
```

如果本次打包还引入独立的 Rust 动态库，再为实际产出的文件追加 `--require`；不假定库名，也不把 Debug/JIT 包当成 AOT 包。若已替换旧版运行时，则改用 `--profile arm64` 并显式列出全部必要项。

## 检查规则与退出码

1. 读取 ZIP 目录，核对目标成员的本地文件头、实际长度、CRC-32 和重名；只接受普通单卷 ZIP 的 stored / deflate，拒绝 ZIP64。目录上限 64 MiB，目标成员每个不超过 256 MiB、最多 512 个、合计不超过 1 GiB。
2. 检查小端 ELF64、AArch64（`e_machine=183`）、程序头范围和每一个 `PT_LOAD` 的文件与内存大小。`p_align` 必须为至少 16,384 的二次幂，且 `p_vaddr` 和 `p_offset` 对该值同余。除 PRoot 的 `libproot-loader.so` 允许 `ET_EXEC` 外，其余项须为 `ET_DYN`。
3. 解析 `PT_DYNAMIC` 的 `DT_NEEDED` 和 `PT_INTERP`，报告常见 glibc 库和非 Android 解释器。这不是完整的动态链接、符号或 API 级别兼容性检测。不能简单把 PRoot 的 `libtalloc.so.2` 当作缺失：原版 `RuntimePathManager.hostProcessEnvironment` 负责准备宿主副本。
4. 默认**不要求**原生库在 ZIP 中以未压缩方式对齐。原版 `app/build.gradle.kts` 使用 legacy extraction，PRoot 可执行文件需要被提取。仅在目标确实从 APK 直接映射库时加 `--direct-zip`，它另查每个库是否未压缩且实际数据偏移是 16 KiB 的倍数。ZIP 对齐与 ELF 段对齐互不替代。
5. `--json` 输出每项的 SHA-256、大小、ZIP 存储方式与数据偏移、ELF 类型、机器号、各段对齐值、依赖和异常。退出码：`0` 为选定静态检查通过，`1` 为检测到不合格的成员或缺失项，`2` 为用法错误、输入不可读或目录无法解析。

## v0.46.0 官方包的实测基线

[发布页](https://github.com/xiaozhe7772222/tianxuan/releases/tag/v0.46.0)对应提交 `4fd6a503b33ec1888824957bfdbbd71735716024`。测试输入是已核对发布摘要的 `TianXuan-v0.46.0-arm64.apk`（38,072,203 字节，SHA-256 `c1a788a4bf3aff927735b262172765fbfa095c6d932739900baf3c790b073061`）。以下列出全部 10 个 `lib/arm64-v8a/` 成员和 29 个 `PT_LOAD`；对齐值另用 GNU `readelf -lW` 逐项复核。

| 文件 | 字节 | 类型 | 各 PT_LOAD 的 p_align（字节） |
| --- | ---: | --- | --- |
| `libandroid-shmem.so` | 14,432 | ET_DYN | 16384, 16384, 16384 |
| `libandroidx.graphics.path.so` | 9,952 | ET_DYN | 16384, 16384, 16384 |
| `libdatastore_shared_counter.so` | 10,360 | ET_DYN | 16384, 16384, 16384, 16384 |
| `libproot-loader.so` | 18,136 | ET_EXEC | 16384, 16384 |
| `libproot.so` | 244,088 | ET_DYN | 16384, 16384, 16384 |
| `libpty_native.so` | 10,680 | ET_DYN | 16384, 16384 |
| `libtalloc.so` | 31,440 | ET_DYN | 16384, 16384, 16384, 16384 |
| `libtermux.so` | 9,928 | ET_DYN | 4096, 4096 |
| `libtranslate_jni.so` | 16,361,048 | ET_DYN | 16384, 16384, 16384 |
| `libzstd-jni-1.5.7-15.so` | 476,288 | ET_DYN | 16384, 16384, 16384 |

共 27 个段的对齐值为 16,384；另两个段都属于 `libtermux.so`。包中该文件与仓库内 `terminal-emulator-0.118.0.aar` 的 ARM64 成员 SHA-256 一致：`8ed70880d8fd4d708d564c0d1dea61379668ac899a88cee0f54ad17a5344e917`。应在上游编译阶段重建或替换不合格依赖，再验证最终包；不能通过 ZIP 重新排布或修改 ELF 头数字代替重建。

本检查器不会修改发布流程或替代现有签名及包身份验证。它不判定清单、资源、DEX、许可证、签名、安装权限、动态库加载、PRoot 启动、PTY 交互或真机兼容性；测试夹具不是可安装 APK。候选包仍需分别验证签名和安装，并在目标页大小的设备上启动、打开终端、测试输入/缩放/退出和后台恢复。
