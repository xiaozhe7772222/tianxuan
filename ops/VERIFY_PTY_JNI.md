# v0.46.0 NativePty：DEX 与 JNI 名称检查

**检查结果：官方 v0.46.0 APK 的 7 个 DEX 原生方法均声明在 `top.wkbin.tianxuan` 下，打包库的 7 个具名导出均属于旧的 `top.wkbin.taixu`。按现源码的短 JNI 名称契约，匹配 0/7。** 这是可静态复核的产物差异，不是已复现的 Android 崩溃或对所有终端路径的结论。

## 本地复现（Node.js 24，无依赖）

输入来自 [v0.46.0 发布页](https://github.com/xiaozhe7772222/tianxuan/releases/tag/v0.46.0)，对应提交 `4fd6a503b33ec1888824957bfdbbd71735716024`。脚本只读已有文件，不下载、安装、提取到磁盘或执行任何 APK 内容。在仓库根目录，将文件名换成实际路径：

```sh
node --test ops/verify_native_apk.test.mjs ops/verify_pty_jni.test.mjs
node ops/verify_pty_jni.mjs --json --sha256 c1a788a4bf3aff927735b262172765fbfa095c6d932739900baf3c790b073061 TianXuan-v0.46.0-arm64.apk
```

第一条命令运行原有 13 项及新增 7 项离线夹具测试，预期退出 0。第二条对该**已知不匹配的旧包**预期退出 1、`checks` 中 7 个 `declared=true` 和 7 个 `exported=false`。对新包使用其自己的 SHA-256 或省略可选 `--sha256`，不能沿用旧包摘要。

- 退出 0：七个具名绑定及输入摘要（若指定）通过。
- 退出 1：方法、导出、类、库或摘要不符合约定。
- 退出 2：用法错误、档案不可读或结构无法安全解析。不可视为已验证。

## 核验范围

APK 共 38,072,203 字节。`classes.dex`、`classes2.dex` 至 `classes6.dex` 均经解析。只有 `classes6.dex` 的 `class_defs` 定义了 `Ltop/wkbin/tianxuan/runtime/pty/NativePty;`；仅在字符串表中出现不算定义。逐项解析其编码方法、所属类、ACC_NATIVE、实例方法属性和 DEX 参数/返回类型。

| 方法 | 期望 DEX 描述符 | DEX | 期望 ELF 具名导出 |
| --- | --- | --- | --- |
| openAndExec | `([Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;II)[I` | 有 | 无 |
| readFd | `(I[B)I` | 有 | 无 |
| writeFd | `(I[BII)I` | 有 | 无 |
| resizeFd | `(III)I` | 有 | 无 |
| killPid | `(II)I` | 有 | 无 |
| waitPid | `(I)V` | 有 | 无 |
| closeFd | `(I)V` | 有 | 无 |

- Kotlin 声明：`runtime/src/main/java/top/wkbin/tianxuan/runtime/pty/NativePty.kt`，Git blob `28f583f092500b9a5833834deb1d1790b63fdedc`。
- C 源：`app/src/main/cpp/pty_native.c`，Git blob `d299f387468c1f8b5f33ebd58f2fba1b7574fc98`，行 103、179、195、217、231、239、246 导出前缀 `Java_top_wkbin_tianxuan_runtime_pty_NativePty_`。
- APK 内 `lib/arm64-v8a/libpty_native.so`，10,680 字节，SHA-256 `5e3f5d7f23285bb38fe99ac0d4887e8300c2bf174ebbce30ad0cfcdd5022ba41`。与仓库 `app/src/main/jniLibs/arm64-v8a/libpty_native.so` 的 Git blob `8a581cfa34cdc6910f68314e91e3bd562755ab6a` 完全一致。
- GNU `readelf --dyn-syms -W` 另行复核：该库只有 7 个具名 NativePty 动态导出，前缀均为 `Java_top_wkbin_taixu_runtime_pty_NativePty_`；未见 `JNI_OnLoad` 导出。可从 v0.46.0 源码树交叉检查：`readelf --dyn-syms -W app/src/main/jniLibs/arm64-v8a/libpty_native.so`。

## 为什么还要检查最终 APK

`NativePty.tryLoad()` 只尝试加载库。原 `NativePtyManager` 与 `LinuxRuntimeImpl.startSession` 在第一次检测为不可加载时走兼容后端；一旦已选择原生分支，随后加载或打开失败会抛出并清理标记，不能推断系统自动改走兼容启动。仅凭库名、ABI、16 KiB 段对齐或 C 源码正确，都不能证明实际装入的 JNI 名称一致。

本门禁针对旧版**具名短符号**，不证明动态注册、重载长名、参数内存布局、签名、执行权限、进程存活或设备加载。标准 DEX 限 035、037 至 040；缺少可用动态符号节的 ELF 返回不可核验。DEX 数量上限 128、合计上限 1 GiB，沿用原 ZIP 成员上限。若新 Rust 实现替换掉旧的 JNI 契约，应按新契约另验，不应为使本检查变绿而保留无用旧库。对照重编 C 也不等于完成 Rust 迁移。Termux 的 4 KiB 对齐问题由另一项检查独立报告。
