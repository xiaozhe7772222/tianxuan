# 固定工作区样例 v1：仅在内存中自检

本步实现[前序提议](REPLAY.md)中的 **Rust 自检函数**，不是 C 导出或 Android 桥。它只接受样例编号，不接受调用方的路径、文本、指针、数据库、句柄、权限或回执。内置的虚拟键是普通字符串，绝不解析为真实目录。无网络或真实读写，不访问原版应用数据。

```rust
use tianxuan_workspace_archive::samples::workspace_sample_v1;
let sample: fn(u32) -> i32 = workspace_sample_v1;
assert_eq!(sample(1), 101);
```

### 输入、返回与失败

| ID | 必须实际验证的结果 | 唯一通过码 |
|---|---|---|
| 1 | 三次合成 upsert 正常返回；三行按下标 1、2、0 转换并展示；七字段和附加诊断逐条相符 | 101 |
| 2 | 三次正常返回；第二次读取显式返回零行，决策、转换顺序、显示均空 | 102 |
| 3 | 三次正常返回；第二次读取抛错，无显示 | 103 |
| 4 | 先实际复现样例 3，再给同一失败历史附加空观察，必须得到 AfterWithoutRead | 104 |
| 5 | 前两次正常返回；第三次 upsert 抛错，未到第二次读取，不返回部分列表 | 105 |

**其他所有 u32 输入返回 −1，实际回放和预期不符返回 −2。** 只有指定编号对应的精确代码才可算该样例通过。3–5 通过表示正确识别了故障，不表示读取或写入成功。缺失调用结果、错误代码或调用方不认识的值均不得展示为通过。任何返回都不授予权限，不能用作数据升级、持久化或实际设备可用性证明。

### 原始字段与独立核对

基于 [v0.46.0 第 157–171 行](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L157-L171) 的[完整合成回放](REPLAY.md)，前序提交 `4a5cc7ef6e3a621797e7b8869a582d45d3852f2b` 的 106 份文件逐 Git blob 核对。历史对照使用缓存 Kotlin 2.3.20、JRE 21，非声明的 Kotlin 2.4.21 或 Android 实测。第四项的伪造证据拒绝是迁移安全检查，不是声称原版提供了同一个接口。

- 五项都从[首次读取](first-read.tsv)数据行 77 的固定目录树实际进入 replay_list。相同别名按原顺序先到者保留，后续退回目录名。没有外部注入数据；验证调用次序及每条入参的 name、path、createdAt、ownsDirectory。正常返回不保证整批提交，异常也不保证回滚。
- [样例清单](samples.tsv)绑定[历史回执](receipts.tsv)与[完整原版对照](replay.tsv)的行号（均从 1 起，不含表头）。LF 版 SHA-256 为 `b017f352ef6d1278800809372ee35dbaa8bcdf9fa6f36a4122c992dfc190885f`。样例 4 与 3 共享正常前缀，另做明确的负向变异；不能靠在其他阶段制造类似错误冒充通过。
- 第一项重读与展示观察按原下标核对四列；三条显示记录再对独立预期逐项比较 name、path、linuxPath、sizeBytes、ownsDirectory、projectType、packageName，不从输入行反推正确值。验证同键顺序、标记来源、原始路径拼写差异、标签提取状态、取消关联观察和大小估算。特别区分旧版有符号合计 −2⁶³、数学合计 2⁶³、一个不可列子树，并保留末尾孤立的 UTF-16 高代理项。该标签不会传给宿主。
- 内部测试逐字还原目录树和所有回执与前序夹具比对，逐一改变三行的全部七字段（共 21 处），另测前缀截断、多余重读、查到同名行，以及伪造证据之前是否真的在第二次读取抛错。公开入口测试包含 0–65,535 各编号、32 个高低位及反码边界、交错并发调用；不是全部 2³² 输入的穷举。生产函数不内嵌 TSV、JSON 或 Kotlin。

### 验收和下一道边界

```sh
node --check evidence/verify-samples.mjs
node evidence/verify-samples.mjs /path/to/tianxuan-v0.46.0
cargo test --locked --offline --lib samples::
cargo test --locked --offline --test samples
cargo test --locked --offline --release --lib samples::
cargo test --locked --offline --release --test samples
```

全量回归、Clippy 和 Android ARM64 库目标命令见 [crate 说明](../README.md)。另用独立纯 Rust 调用端链接主机 release rlib，实测编号 0、1、2、3、4、5、6、u32::MAX 依次为 −1、101、102、103、104、105、−1、−1；同一调用端编为 ELF64 AArch64 目标文件，引用的是该 Rust 函数的修饰符号。库中未发现同名未修饰 C 符号或整份样例/回放表头。目标文件没有在 Android 上运行。

将来若接入预览，应在单独的桥提交中绑定本函数，保留原任务 ABI，逐一验证导出、调用结果与缺符号失败。当前未修改桥或 APK。即使后续集成通过，界面也只能标注“内置样例自检”，不能声称已读取或迁移现有工作区。
