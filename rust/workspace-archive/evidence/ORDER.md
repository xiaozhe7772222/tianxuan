# listProjects 的稳定排序：只返回原行号

这一步隔离 `WorkspaceManager.kt:170` 的 `sortedBy { it.name.lowercase() }`。**不运行 listProjects 本身**：原版这次查询可能创建目录和写入登记。实现只接收[过滤结果](PROJECTION.md)与原名称，返回排序后的原行号，不改变名称、路径、时间、所有权或输入顺序，不取得使用目录的权限。不要把它用于[观察流](OBSERVE.md)。

## 锁内外和副作用

依据 [v0.46.0 / 4fd6a503b33ec1888824957bfdbbd71735716024](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 的[源码锁](contract.json)。对照 `ec34a6fc419fcb27aaeedce5b311a43e92890f8c` 的 80 份 crate 文件另建副本。

| 阶段 | 旧源码与约束 |
|---|---|
| 154–158 行，登记锁内 | 尝试 mkdirs，未检查布尔返回值；第一次 listAll 后保留所有名称。规范化成功的 path 才加入已知路径集合。这里的查询失败不证明目录不存在。 |
| 159–166 行，仍在锁内 | [候选发现](DISCOVERY.md)后依次 findByName。只有复查仍为 null 时才调用 upsert，使用 name、dir.path、dir.lastModified()、ownsDirectory=false。DAO 使用 REPLACE，锁不是覆盖许可，也不等于数据库事务。此排序器不产生或执行插入指令。 |
| 167–169 行 | **第二次** listAll 的结果才是下一阶段输入，不能用第一次结果拼接候选代替。离开锁后先做目录与祖先过滤，留下的原行才参与排序。 |
| **170 行，本次实现** | 用原始 name 生成小写键，稳定升序。相同键不合并，不附加名称原文、path、createdAt 或 ownsDirectory 作第二排序条件。 |
| 171 行 | 排序后才逐行执行 [projectFromEntity](PROJECT.md)，返回空或抛错的行由 mapNotNull 与 runCatching 丢弃。排序器不预先转换、不重新筛选，也不能据输出行号认定工程一定可展示。 |
| 150–152 行，对照 | observeProjects 的单批只过滤和转换，没有本次的发现、写入和排序。 |

WorkspaceManager.kt 的 Git blob 为 `baf1abe5b45cf128c7129cf8973d58c9835b7173`。另核对 WorkspaceEntity.kt 12–19、26–33 行（`4767fe96a6a1f4f50f027061cef482a6e6b1e8a7`）和 PersistenceRepositories.kt 215–220 行（`fdad250f3443d59d46b2cb8b7580da1f9f0bc5a1`）。listAll 按 createdAt 升序；同一时间并无第二排序字段。相等小写键只保持**实际传入次序**，不推算数据库次序。

## 输入、比较和已知运行时依赖

- `order::sorted_rows` 接收 Projection 与每个原行对应的 Name。数量不同返回 RowCount；只对留下的原行取键。过滤后不足两行直接返回，原比较器也不需要运行。输入按位置对应，数量相同不能证明来自同一批。
- `order::lowercase_key` 仅产生比较用的 UTF-16 码元，不修剪、不归一化、不做大小写折叠或自然数排序。空白、内嵌零、旧版超长名称和孤立代理项都保留。新名称的 64 码元校验不是本次比较条件。按无符号 UTF-16 逐码元比较，较短的相同前缀先排；不能替换成 Rust UTF-8 字节序、拼音或本地化比较。
- 例：`10` 在 `2` 前；`SS` 与 `ß` 不同键；`İ` 转为 `i` 加 U+0307；U+10000 的首码元 D800 排在 U+E000 前。排序键不能当原名、主键或路径保存。
- 上下文仅在含大写 **Σ** 的已比较名称需要额外输入。JRE 21 通过 Locale.ROOT 的 BreakIterator 判定词边界；在同一段内前方有 cased 字符且后方没有时才用 ς，否则用 σ。参照中 `A-Σ` 得到 `a-ς`，`A Σ` 得到 `a σ`。简单替换或默认 Unicode 小写会失真。
- 仅在此情况下，Name.word_boundaries 需要该原名的实际分词观察：按 UTF-16 偏移列出每个码点起点处 isBoundary 为真的位置，从 0 开始，最后补名称长度。Rust 不猜词界。缺失、非递增、越界或切开有效代理对的输入返回明确错误及原行号，不给出部分顺序。只能检查形状，不能证明观察真实完整；**未实现独立分词器**，没有宿主或设备分词证据时不可声称所有名称在 Android 上均同序。
- 为避免依赖当前 Rust 或 Node 的 Unicode 版本，采用本次 JRE 21 参照生成的[紧凑区间](../src/order_ranges.rs)。这是一份明确版本的兼容配置，不主张任意 JVM 或 Android 的大小写表完全相同。

## 离线参照和复算

1. 从已锁定源码提取第 170 行、同一行的键表达式及去除 Room 注解的实体声明。原比较器运行在本地合成行上，比较后检查对象仍是对应原行；默认语言和土耳其语环境输出逐字节一致。编译字节码确认 Locale.ROOT、String.toLowerCase、compareValues、sortedWith。没有运行注册表、文件访问、协程或 Android。
2. 使用缓存的 **Kotlin 2.3.20** 编译器/标准库与 OpenJDK **21.0.13.1**。工程声明 **2.4.21**，不把本次结果当作该版本或设备验证。标准库哈希见 [SIZE.md](SIZE.md)。本机 `javap -p -c` 对 java.lang.ConditionalSpecialCasing、java.lang.StringUTF16 输出的 SHA-256 分别为 `74be5d123caddf06330dc55580b432d3501585c055338ecb7431220f5fb37a70`、`32fdeb0ab6d1ad293bdd176f30063f510920f552fa5200b3d065bf238965b5a1`。
3. 枚举 U+0000 至 U+10FFFF，包括孤立代理码元，共 **1,114,112** 个位置。逐个运行原键表达式；1,433 个发生变化，其中 1,432 个单码点变化压缩为 181 个带步长的区间，只有 U+0130 扩展。另按上述 JRE 的 isCased 字节码核对 Character.getType 为 1–3，以及十进制 688–696、704–705、736–740、837、890、7468–7521、8544–8575、9398–9449；合计 4,251 个位置，148 个区间。这不是用“有小写变化”反推 cased。
4. 每个位置编码为一个 cased 字节、一个输出码元数字节、随后大端 UTF-16 键。按上述顺序串联，原参照 SHA-256 为 `2fd2bb9199029903d821691da37f1f649dbb882b2522c4a1e5a98eab835af51b`。Node 解压 Rust 区间并按相同编码全量核对；Rust 另对函数实际输出全量计算 FNV-1a 64 回归值 `8a05e6476e23cb5a`。
5. [order.tsv](order.tsv) LF 版 SHA-256 为 `87ebc27c0b9c96e276605ee5610efb15f460bd96f445bb638f665b692e2332c5`。K 行依次给名称编号、原始码元、必要时的分词偏移、原版键；每个码元用 4 位十六进制。B 行给批次编号、名称编号列表、短横、排好序的**批内零起原下标**。短横表示空值或不需要观察。
6. [Node 校验器](verify-order.mjs)重建 16 组名称及旋转/逆序、40 × 40 个 Σ 左右文、空批、单条和整集正逆序。去重后 1,734 个键，1,604 个涉及分词，353 个词尾 ς 与 1,330 个普通 σ 位置；252 批、8,239 个排序行号。Rust 还验证 4,096 个不同原名同键稳定性、过滤先后、坏观察、孤立代理和原值保留。该矩阵不是任意长度所有字符串的穷举。

```sh
node --check evidence/verify-order.mjs
node evidence/verify-order.mjs /path/to/tianxuan-v0.46.0
cargo test --locked --offline --lib order::tests
cargo test --locked --offline --test order
cargo test --locked --offline --release --lib order::tests
cargo test --locked --offline --release --test order
```

完整离线回归、Clippy 和 Android ARM64 库目标核验见 [crate 说明](../README.md)。
