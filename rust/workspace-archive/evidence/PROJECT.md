# 单条工程：四列登记到七个显示字段

`project::project_from_entity` 只组合一行合成登记和一组独立观察。输出区分**旧版返回 null、查询抛错、成功展示**。不发现目录、不查询或更改登记、不排序或过滤整张列表、不访问文件或设备。不包含 UI、Android 桥接、终端、挂载或 WebChat 操作。可展示不等于可读写、可删除、可重新登记或已授权。

## 版本与复现范围

依据 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 和 [源码锁](contract.json)。在与 `af4ab808ef3afef1a2e125792a4e96092b508d3f` 的 70 份 crate 文件逐一比对后另建副本。

- WorkspaceManager.kt，Git blob `baf1abe5b45cf128c7129cf8973d58c9835b7173`。原样执行 546–560 行 projectFromEntity 和 101–109 行 WorkspaceProject 声明，以同一文件 34–47、529–531、563–601、718–721、920–934 行作为被调函数。调用处记录阶段，不把这个转换误报成上层调用完成。
- WorkspaceEntity.kt，`4767fe96a6a1f4f50f027061cef482a6e6b1e8a7`，13–19 行的四列值，参照中去掉 Room 注解。WorkspaceArchive.kt，`af8de94e4c57946626b9066791b9b7bdd446d22e`，29–30、35、37 行的暂存谓词；WorkspaceProjectIndex.kt，`c2ad8059325b70531e9c348dc9ef7f6d697e2cc9`，11、13–14、75–77 行的标记名、容量和字段查询。
- 参照使用合成 File、已给定的文本和规范化观察。大小阶段沿用标准库 FileTreeWalk 与内存 File 子类；原两处静态符号链接检查换成合成观察，已检查编译字节码。JRE 21，离线 Kotlin 编译器和标准库 **2.3.20**。项目声明 **2.4.21**；没有在该版本或 Android 设备上跑过。版本差异和所用标准库的哈希见 [sizeOf 证据](SIZE.md)。

## 阶段、短路与七个字段

1. D：初始 isDirectory 为假就返回 Hidden::NotDirectory，不再查询列表。抛异常和返回假分开。
2. L：初始 list 为 null 时，旧版 hasPendingImport 将其视为应隐藏，记录 Hidden::ListingUnavailable。若直接子项名称等于 `.tianxuan-import-staging` 或以 `.tianxuan-import-staging-` 起始，记录首个命中下标 Hidden::PendingImport。不区分条目种类，区分大小写。列表抛异常另报 ListingThrew。合成名称中的空值、点段、斜杠、NUL 属于无效输入而非 OS 异常；到达暂存命中后不再继续校验后面的名称。
3. T → P：复用[类型判断](DETECTION.md)，再以该类型选择[文本显示标签](PACKAGE_LABEL.md)。类型查询异常向外传播；包名辅助函数自身吞掉的异常仍返回空值，不能把它升级为整行失败。
4. G → B：复用[guest 标签](GUEST_DISPLAY.md)，不触发共享访问提示判断。只有路径转换成功后才复用[大小估计](SIZE.md)。若任一阶段失败，不交出部分记录。初始名称列表、类型查询、文本探测、规范观察、大小遍历互相独立，不能假定它们是一个原子快照。
5. 只有全部通过才返回 Conversion::Display。旧版的调用方有时使用 runCatching 丢弃异常行，有时在登记后报告 IO 失败。这里保留 Failure 分类，不替调用方处理。

| WorkspaceProject 原字段 | Rust Fields 与依据 |
|---|---|
| name | name，原登记名称，不用目录名或标记别名替换，不自动去空格。 |
| path | path，原登记字符串，不用规范观察覆盖。与规范键有差异时额外保留 stored_spelling_differs。 |
| linuxPath | linux_path.display_text()，独立规范观察得到的显示文本，可与原路径或登记别名不同。空间根也可显示，不因此成为有效工程根。 |
| sizeBytes | size_bytes，按原版 Long 回绕。review.estimate 分别保留数学观测和、链接排除、不可列目录和溢出标志。即使为正或为零也可能回绕，不等于实际占用或完整统计。 |
| ownsDirectory | owns_directory，逐字复制登记布尔值，不套用构造默认 true，不得据此取得删除资格。 |
| projectType | project_type，精确标记或结构回退所得枚举，另存 type_basis。 |
| packageName | package_name，借用原始 UTF-16 捕获值；空值原因见 label_status。可含截断代理项，不能用于确认应用身份。 |

createdAt 在输入保留，原函数不读取，不输出。初始列表里有解除关联标记时，**原函数自身不因此隐藏**；本步保留 unlink_observed 提醒调用方，这不撤销解除关联，也不放宽发现、文件服务或终端的独立限制。Review 是迁移诊断，不是第八个显示字段，也不写回登记。

## 合成差分

[project.tsv](project.tsv) 固定 LF 版 SHA-256：`4aabed1a35e9983dcd248552d1d95ade35c02e985accd11aed8b66d07fcb5d07`。前六列为输入代号，随后为阶段、旧结果、七个字段。异常和 null 行的七列使用占位短横线。成功行的 packageHex 是每个 UTF-16 码元四位十六进制，空值为短横线。

| 输入列 | 合成场景 |
|---|---|
| row | A 旧路径与别名，B 同名自有，C 保留名与共享路径，D 带空白的原名。覆盖两个布尔值以及 Long 首尾值。 |
| gate | 0 非目录，! 目录查询抛错，N 列表 null，E 列表抛错，L 旧暂存，P 仅新前缀，T 带后缀，S 后方暂存，U 解除标记，M 项目标记，C 空列表，F 相似但不命中。 |
| typeCase | G/A/F/R 使用四类精确标记；g/a/f/r/d 用未知标记，分别回退到通用、Gradle、Flutter、APK、DEX。! 查询抛错。 |
| labelCase | Y 有效，M 缺失，N 不可探测，! 辅助查询失败，G 包括 Groovy 回退，C 包括注释、键内子串、非成对代理项。 |
| guestCase | I 内部、N 嵌套、S 共享、R 共享根、P 内部根、x 根外，d/i/s 为目标、内部根、共享根查询失败。 |
| sizeCase | F 普通，P 局部不可列，W 回绕为负，Z 回绕为零，L 链接目录，T 部分计数后抛错，C 起点已不是目录或文件，R 起点变为文件，B 回绕且局部不可列，D 起点查询抛错。 |

- 12 个入口状态 × 5 个下游组合，2 条登记 × 10 个类型 × 6 个标签，3 个类型 × 9 个 guest 状态 × 10 个大小状态，4 条登记 × 4 种精确类型 × 5 种显示空间 × 6 个估计状态。共 930 组，5,008 个阶段。
- 676 行成功逐字段对照、30 行返回 null、224 行抛异常。成功行中 GENERAL 144、ANDROID 188、REVERSE 200、FLUTTER 144；非空显示标签 490，回绕 274，局部不可列 184，后二者可同时出现。
- Node 独立复核源文件、矩阵、阶段和七列。Rust 另验故障遮蔽、坏输入、时间与所有权、解除标记、空标签异常、非成对代理项、局部与溢出估计并存。前序四个单元的完整差分由验证脚本一并运行。

```sh
node --check evidence/verify-project.mjs
node evidence/verify-project.mjs /path/to/tianxuan-v0.46.0
cargo test --locked --offline --test project
cargo test --locked --offline --release --test project
```

完整离线回归和 Android ARM64 库核验见 [crate 说明](../README.md)。
