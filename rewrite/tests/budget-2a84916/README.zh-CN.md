# 2a84916：逐名预检，不是下一版发包记录

固定 `2a84916606e2f58dca830f483cdc88bcd6ee4636`，双父 78353d5、be81b7f。[五棵源码树](snapshot.json)仍使用 `0.1.10+11`，**未分配新版本**；已经归档的 [ac98835](../../build-attempts/ide-preview-ac98835/) 不作替换。本次没有在 2a84916 跑产品测试、重编 AOT、构建 APK、签名或触碰设备。

## 来源检查

产品文件必须相对仓库根目录取名。实际核对了 Git 中 503 个路径的 mode、blob 和本地精确字节；502 个不同 blob，共 6,819,149 字节。使用 R55 清单中非 UI 的 408 件，以及 UI26 真正的 `flutter/tianxuan_flutter_ui` 95 件，未采用曾经误入 `rewrite/flutter-ui` 的同尾路径。R55 独立测试使用的还是 UI24，不能证明新组合。相对 ac98835 共 261 个原样、12 个变化、230 个新增，没有删除：

| 产品树 | 路径数 | 原样 | 变化 | 新增 |
| --- | ---: | ---: | ---: | ---: |
| flutter/tianxuan_flutter_ui | 95 | 87 | 5 | 3 |
| tablet_app | 60 | 56 | 1 | 3 |
| rust/agent-core | 233 | 5 | 4 | 224 |
| rust/android-bridge | 3 | 1 | 2 | 0 |
| rust/workspace-archive | 112 | 112 | 0 | 0 |

应用的 Android 子树及 Pub 锁未变；agent-core 与 bridge 两个 Cargo 锁都使用同一组 24 个外部 crate，本机对应归档逐项 SHA-256 吻合。入口在聊天页挂载只读预算面板，第四个 Rust 导出声明是 `tianxuan_session_history_limit_v1`；仅为本地标量预算，不是联网对话。未证明当前组合的 ABI 运行、APK 收录、宿主授权或实际工作区访问。

## 需要逐名核对的测试

[旧门](../post018-budget/)的 463 个 Flutter 和 172 个 Rust 名字先与 ac98835 两份实际通过表完整比对，再分别并入 [45 个 Flutter 新名](flutter-delta.tsv) 和 [381 个 Rust 新声明](rust-delta.tsv)。增量 TSV 无表头和结果列，按 UTF-8 字节序排列。重跑、变体和循环输入不另外计数。

- Flutter：47 个测试文件共 **508 名**。UI 367 + UI25 重挂载/交接 10 + UI26 快速打开焦点 23 = 400；应用 94 + R55 预算面板 12 = 106；诊断 2。应用与诊断名字用 R55 单独记录交叉核对，12 条在 106 内。此前专项不是这 508 条的合并运行结果。
- Rust：156 个 .rs 中 87 个有显式测试，按 crate、Cargo 目标、模块限定名共 **553 个声明**。agent-core 单元 12、集成 365、示例 3；bridge 单元 9；workspace-archive 单元 11、集成 153。通常目标合计 550，另须在 agent-core 显式运行 `cargo test --locked --offline --example session_probe` 的 3 个，结果表目标写 `example:session_probe`；不把文档测试混入。R53 状态 3、示例 3、R54 桥 9 专项仅核对这些子集的名字。此前仅 R53 的桥还没有第四个导出。
- 逐项检查嵌入路径：90 个直接的 include_str!/include_bytes! 引用及 context_inventory 中经 files! 展开的 18 项，共涉及 69 个不同路径。测试子模块 projector、review、list、replay、samples::tests 按所属父目标归并。workspace-archive 的 pipeline.rs 另有 4 个 compile_fail 文档段，位置和预期诊断在快照内。声明预算不是 Cargo 实际发现的证明。

## 离线复核

在本目录运行，仅需 Node.js 24 与同分支旧证据。源码核对时，REPO 必须是已有完整或已有所需树对象的本地仓库，不允许按需下载；不需要 checkout。

```sh
sha256sum -c FILES.sha256
node --test budget.test.mjs
node budget.mjs
GIT_NO_LAZY_FETCH=1 GIT_ALLOW_PROTOCOL=none git --no-lazy-fetch --no-replace-objects -C "$REPO" ls-tree -r -z --full-tree 2a84916606e2f58dca830f483cdc88bcd6ee4636 -- flutter/tianxuan_flutter_ui tablet_app rust/agent-core rust/android-bridge rust/workspace-archive | node budget.mjs tree
node budget.mjs source < "$COMPUTED_SOURCE_SHA256"
node budget.mjs flutter < "$FLUTTER_RESULT_TSV"
node budget.mjs rust < "$RUST_RESULT_TSV"
```

source 接收由公开产品树独立重算的 503 行清单：按相对路径的 UTF-8 字节序排列，每行 `小写 SHA-256 + 两空格 + 相对路径 + LF`。tree 和 source 仅核输入摘要；前者不代表每个 blob 已经落盘。测试结果沿用旧门的四列 TSV，少名、多名均需复核。退出码 0 表示静态预算、摘要或名字集合匹配；1 表示输入无效；2 表示不一致。可构造的 TSV 绝不证明实际执行。后续合并、修复或更换版本后应锁新提交，不能用本次预检代替新版本证据。
