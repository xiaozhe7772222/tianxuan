# 2a84916：五树合并源的离线实测

本次运行只对应 `2a84916606e2f58dca830f483cdc88bcd6ee4636`。双父 78353d5、be81b7f。源码的 pubspec 仍为 0.1.10+11；不能把旧版本号当成另一个已发布包，也不覆盖 [ac98835 的旧 AOT 记录](../ide-preview-ac98835/README.zh-CN.md)。

## 结果

- [503 个产品输入](source.sha256)逐件校验。实际 UI 是 UI26 的 95 件，不是独立 R55 测试搭配的 UI24。源文件在各阶段后保持原摘要。
- Dart 两次严格分析均无问题。[Flutter 结果](test-results.tsv)共 **508/508**：40 个 UI 文件 400 个名字，应用 6 文件 106 个，另 1 文件 2 个诊断。47 个测试文件全部加载，名字恰好与[执行前预算](../../tests/budget-2a84916/)一致。未打乱顺序，不把合成 widget 测试当成平板交互。
- [Rust 主机结果](rust-test-results.tsv)共 **553/553**：agent-core 默认测试 377（单元 12、集成 365），独立示例 session_probe 3，android-bridge 9，workspace-archive 164。默认目标合计 550；另跑 3 个示例测试后才和预算相等。每个 Cargo 目标均核对测试名、数量及无失败、忽略或过滤。另有 [4 个 compile_fail 文档测试](rust-doc-results.tsv)通过，按 src/pipeline.rs 的行号与源码中的预期错误码登记，不计入 553。另发现并通过 1 个正向 rustdoc，故文档合计 5 个。
- [11 个执行阶段](execution.json)记录退出码、私有日志 SHA-256、隔离标记及分组摘要。每个进程启动前核实新的网络命名空间只含 lo。每轮单并发；Flutter 全部结束后才启动 Rust 测试。未发布含本机路径的原始日志。

### 一次回执解析中断

agent-core 的 Cargo 命令退出 0，377 个常规名字与预算完全一致。它还运行了 src/session/assembler.rs 第 212 行的正向文档示例 `session::assembler::prepare_assembly`，该例不属于 553 个显式测试或 4 个 compile_fail。原回执解析器只认识四个预期编译失败项，遇到这个额外结果时退出 1。保留第一次退出与日志摘要，核实原源码位置和完整名字后，用修正的回执解析器读取同一份原日志，再继续其余三组。没有重跑核心套件、改产品源码或忽略未知项。

## 输入和运行条件

1. 依据 [2a84916 预检](../../tests/budget-2a84916/snapshot.json)，在空目录按五树路径复制原始字节，另用一份独立 UI 副本跑组件套件。使用已恢复的 Flutter 3.50.3、Dart 3.14.3 和 Rust/Cargo 1.85.1，本次没有下载或更新依赖。113 份不同的 Pub 归档对应工具锁 101、应用锁 27（两者共同的 15 份只计一次）；另对比工具和本轮私有缓存实际展开的文件。Cargo 私有副本的 24 份归档和展开的 1,206 个文件逐件核验，排除 Cargo 自建的 .cargo-ok 标记。
2. UI 包没有入库锁，用应用锁作临时输入，运行 `dart pub get --offline`。UI 单独解析后不再需要 flutter_lints 与 lints，剩余 25 份托管依赖的名称、版本与 SHA-256 均为应用锁子集。应用副本使用 `dart pub get --offline --enforce-lockfile` 保持原锁。两者均核工具版本和 package_config 指向的已验缓存；应用使用真实相邻 Flutter 包。
3. UI 分析为 `dart analyze --fatal-infos lib test tool`，应用分析为 `dart analyze --fatal-infos lib test diagnostics`。用已钉的 Flutter 工具快照、禁止遥测和版本检查，等价于在各自项目目录运行 `flutter test --no-pub --concurrency=1 --reporter expanded test`；另在应用目录单独指定 `diagnostics/fixture_behavior_test.dart`。
4. 依次进入 agent-core、android-bridge、workspace-archive 运行 `cargo test --locked --offline --jobs=1 --target-dir "$HOST_TARGET" -- --test-threads=1`，在 agent-core 默认测试结束后单独插入 `--example session_probe`（位于参数分隔符之前）。同一轮共用全新的主机 target，禁用增量，dev/test 调试信息级别 0，未关断断言或跳过测试。

## 不启动构建的复核

本目录执行。结果表只用于名称和状态对照，不能单靠表格证明已运行。完整审计在有私有记录的环境中从阶段退出码、原始日志和源文件重新读取，而不是用预算填入通过结果。

```sh
sha256sum -c RECEIPTS.sha256
node ../../tests/budget-2a84916/budget.mjs source < source.sha256
node ../../tests/budget-2a84916/budget.mjs flutter < test-results.tsv
node ../../tests/budget-2a84916/budget.mjs rust < rust-test-results.tsv
```

只做主机测试。没有编译 Android 原生库、运行 AOT、Gradle、签名、安装或使用设备。既未验证新 Android 库的导出，也未证明用户项目授权、联网对话或实际平板表现。
