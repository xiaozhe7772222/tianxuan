# 独立预览 0.1.8+9：离线测试与 ARM64 中间产物

提交 `01c9836255dc7016536610d9461b1493531b4196`。**仅到 AOT，退出码 0。没有 APK，没有执行 Gradle 组包、R8、lint、签名、zipalign、安装或平板验收。** 这是原环境断开后重新运行的结果，不是恢复的旧日志。旧环境最后可确认的是 UI 310 项通过和 Rust 编译完成，应用分析已启动，之后无法确认。不沿用旧进程结果。

- [输入门](input-check.json)与[源码清单](source.sha256)重放后与此前摘要一致。双父与四棵树 146 项、1,681,737 字节全检；输入门中的 false 只指该预检。纯临时示例，无真实项目、WebChat、模型、PTY、Root 或 chroot 接入。UI22 的上一级、刷新目录和目录重试保护未合入。
- 两次严格静态分析均通过。单并发[测试逐名结果](test-results.tsv)为 UI 310、应用 30、诊断 2，共 35 个文件 342 项。逐项核对[0.1.7 原 319 项](../ide-preview-9e0f7c0/test-results.tsv)未减少；新增 8 项与其独立失败诊断名称及文件摘要一致，另有 15 项输入控制。这里不是 342 项平板测试。
- 重新运行前先后遇到 Python 子进程参数冲突、Dart VM 不接受错误位置的统计开关，均未产出 AOT。修正封装后在新目录从头按固定锁文件运行；Flutter 使用工具包配置、固定快照和快照后的 `--suppress-analytics --no-version-check`。全部命令在隔离网络命名空间中仅启用 lo，Pub、Cargo 离线，使用单独的缓存副本。工具版本见 [pins.json](pins.json)。
- [AOT 声明输入](aot-inputs.sha256)有项目 23 项、Flutter SDK 697 项、Pub 488 项；外部项与 [0.1.6](../../build-evidence/ide-preview-a99442f/aot-inputs.sha256)逐字节一致。它不是完整的文件访问日志。[11 项中间产物](staged-inputs.sha256)是 9 项 AOT 声明输出、.last_build_id 和 ARM64 Rust 库；仅检查未组包 ELF，不等于 APK 对齐。摘要、锁和退出状态见 [attempt.json](attempt.json)。
- SDK 元数据与 AOT 分开复核。[XML 对照](xml-report.json)中 Build Tools 36 由本地 sdklib 32.3.1 识别生成且与旧 SHA 一致。Build Tools 37、平台 37.1、NDK 从官方 repository2-3.xml 逐字段复制并由 SDK 识别；三份新 SHA 与原回执不同。记录的字段摘要比较的是官方记录和新文件，**未取得旧 XML 原文，不能断言差异仅为排版**。未自动接受许可。
- 复核时[原 1,095 项镜像](../../build-evidence/ide-preview-a2a50c6/mirror.sha256.tsv)仍缺 374 项。环境阻断后未绕过限制。[10 项复用](maven-reuse.tsv)只取本地已校验 Gradle 9.5.0 发行包中与所缺文件完全相同的字节；镜像缺项不等于构建实际依赖的数量。原签名未恢复，不提供同包名新签替代物。
