# 0.1.7（8）中止记录：无 APK，文件栏竞态未修复

`9e0f7c037ecdee726c5772633c7560a9eeb26db1` 只用于内部取证。**没有 APK、签名、安装或设备验收**。固定源内 319 项通过，但另加的 8 个文件栏回归全部失败。不得把这些结果当作本版验收通过，也不得用别的构建覆盖此版本。

## 两个独立问题

1. **文件栏误打开。** 在相同 UI 的另一份副本中，只加 `test/explorer_target_stale_test.dart`（SHA-256 `adf840993c604899aff013ebaa2160e92bd29033a4e4644f26313f46c11f689b`）。切换到 src 后，显示的旧“打开 a.txt”可请求并未列出的 `src/a.txt`。UI 的 `lib/src/workspace_views.dart:282` 在点击时重算路径，`lib/src/workspace.dart:144–155` 使用已经改变的目录。[八项复现](explorer-diagnostics.tsv)包括列表加载中、同名返回、按下与抬手跨目录、旧空编辑器和旧文件/目录行。记录的是合成 MemoryFiles 请求，不是用户文件、真实平台输入或已安装包上的观测。
2. **组包未完成。** 一次 Gradle 离线尝试退出 1，报告 daemon 意外退出。末尾任务名含 R8 与 lintVitalAnalyzeRelease，但不能据此断言哪个任务导致失败，也未证实内存不足。[日志摘录](assembly-excerpt.txt)保留相关行的顺序，任务名出现不等于已完成。没有重试，不补写 APK 长度、应用签名或 16 KiB 对齐结果。[机器记录](attempt.json)含原始日志摘要；原始日志另存，不上传本机路径。

## 已核实的范围

- [输入](input-check.json)：基于 [0.1.6](../../build-evidence/ide-preview-a99442f/README.zh-CN.md) 和 UI20 `bd66fb94939b07eee54a66b5f36917d299fc9904`。仅四棵产品树，[143 项源文件](source.sha256)共 1,661,017 字节；UI 84、应用 47、两棵 Rust 9 + 3。两次独立输入复核结果一致。输入门的 false 字段只描述预检阶段。UI 变动 12 项，应用只改版本并加说明；Android 配置、Rust 和应用锁文件未变。不接现有工作区、WebChat 或 chroot。
- 应用、UI 严格静态分析均通过。[固定源内测试](test-results.tsv)共 33 个文件：应用 30、文件头与旧快照诊断 2、UI 287。用[预验单](../../tests/preview-017-plan/README.zh-CN.md)对照旧 248 项和 71 项增量，逐名缺 0、多 0。额外 8 个失败**不在这份固定源测试表中**；它们在同版本独立副本上用相同 UI 锁执行，退出 1，逐条匹配首次失败的名称和实际值。
- [1,208 项 AOT 声明输入](aot-inputs.sha256)包括项目 23、Flutter SDK 697、包缓存 488；这不是完整的文件访问日志。[11 个预置输入](staged-inputs.sha256)为 9 个 AOT 声明输出、.last_build_id 和 ARM64 Rust 原始库，已按摘要核对。这些是编译输入输出，不是可安装归档。[共用输入](reused-inputs.sha256)逐一复查工具、SDK、Gradle 及 1,095 份本地 Maven 文件。
- 使用与 0.1.6 相同的 Flutter 3.50.3 / Dart 3.14.3、Rust 1.85.1、JDK 21、Gradle 9.5.0、AGP 9.3.1、NDK 30.0.15729638。离线解析锁、关闭遥测及版本检查，独立网络命名空间只含回环。Gradle `--offline --no-build-cache --no-scan --no-daemon --no-watch-fs --max-workers=2`，只排除已提前独立生成的 `:app:compileFlutterBuildRelease`，未禁用 lint 或 R8。

```sh
# 仓库根目录，仅核名，不运行 Flutter 或设备
node rewrite/tests/preview-017-plan/audit.mjs --version 0.1.7+8 < rewrite/build-attempts/ide-preview-9e0f7c0/test-results.tsv
# 带独立诊断文件的 UI 副本，沿用上述离线环境，预期 8 项失败
flutter test --no-pub --concurrency=1 --reporter expanded test/explorer_target_stale_test.dart
```
