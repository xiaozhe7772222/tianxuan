# 第一次读取：分开保留名称和规范键，再推导发现候选

`first_read::review_discovery` 对应 WorkspaceManager.kt 157–161 行。只输入虚拟登记、规范路径观察和合成目录树，输出候选及重复/未解析诊断。**到候选为止**，没有目录操作、Room、复查、upsert 或设备接入。候选不证明路径安全、授权、目录所有权或已登记，不能直接用于写入、启动或删除。

## 来源与副作用边界

[正式版 v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)，[源码锁](contract.json)。在独立副本核对提交 `6471c7907b6b7911d335ca8b7af35b2c20564269` 的 91 份 crate 文件。

- WorkspaceManager.kt，Git blob `baf1abe5b45cf128c7129cf8973d58c9835b7173`。原版 154–156 行进入登记锁并尝试 mkdirs，不在本步中。157 行读取所有登记；158 行逐项收集成功的 canonicalPath；159–161 行另传入全体名称、工作区根与真实名称校验。162–168 行还会逐名复查、可能写入并重读；本步不实施或预测这些操作。不能用第一次读取加候选代替[第二次读取后的列表](LIST.md)。
- WorkspaceEntity.kt，`4767fe96a6a1f4f50f027061cef482a6e6b1e8a7`，12–19、26–27 行。按实际给定的首次读取顺序保留四列。name 按原值占用，不 trim、不折叠大小写、不用新建校验丢掉旧名；path 的独立规范观察才参与路径比较。createdAt 和 ownsDirectory 不影响本步的成员判断，候选绝不继承旧拥有权。
- WorkspaceProjectIndex.kt，`c2ad8059325b70531e9c348dc9ef7f6d697e2cc9`，75–125 行；WorkspaceArchive.kt，`af8de94e4c57946626b9066791b9b7bdd446d22e`，28–37 行。复用[原发现规则](DISCOVERY.md)，包括深度、UTF-16 名称顺序、名称回退、取消关联、暂存、链接、不可列与普通标记。仍假设合成树和标记观察稳定，不模拟 type 与 name 两次读取之间发生替换。

## 两个独立集合

1. FirstRead::Threw 报 ReadThrew，不能当成空表。已有行的 canonicalPath 异常只让**这次**路径查询失败，记录 Scope::Unresolved；原名称仍占用。绝不用 path 原文、别名或其他行的查询值填补缺失。即使旧名称无效、路径在外部、目录不在快照中，也不释放名称。
2. 每行分别记录与第一条相同名称、相同成功规范键的原下标。未解析不是共同的键。同路径异名不擅自合并；重复 name 违反 Room 主键约束，只作为坏输入压力对照原版两个 toSet 的行为，不选赢家、不建议覆盖。与[是否能重新关联的冲突复核](RECONCILIATION.md)是不同问题。
3. 原版以完整绝对键判断候选是否已登记或其下是否存在登记后代。候选必在规范根之下，因此命中这两类比较的已知键也必是根的严格后代。Rust 保留成功规范键总数及根本身、根外、根下三种关系，只把唯一的严格后代键按原段边界传给相对树。根为 `/` 时直接去掉首斜杠，不拼成双斜杠。没有大小写转换、空白删改、反斜杠改写或路径补全。Node 与原参照直接比较绝对键，不依赖这个投影。
4. 根 canonicalFile 抛错返回 RootCanonicalThrew；根 listFiles 抛错返回 ListingThrew。二者均在逐行 runCatching 之外。根 listFiles 返回 null 则成功但候选为空，root_listed=false，与确实列过的空目录区分。无效规范键、坏根或坏树作为合成输入错误单独拒绝，不伪装成查询异常。
5. 例：旧行名称 Alias，原文恰好指向 app，但规范观察失败。若合成 app 目录含 type 和 name=Alias，Alias 仍被占用；没有有效路径证据时旧版可以回退到 app，形成非自有候选。它不是重新认领该目录的许可。

## 合成原版对照

取原 157–161 行、936–940 和 950 行名称规则及完整 discover、field、staging、hasPendingImport。首次读取与 File/Files 全部采用合成对象，只在 discover 入口记录两个集合及原行号；标记沿用既有有界 UTF-16 快照。字节码核验调用了合成 listAll、逐行 canonicalPath 和原发现函数，没有实际 File、Files、findByName 或 upsert 调用。离线 JRE 21、Kotlin 编译器和标准库 **2.3.20**；项目声明 **2.4.21**，未在声明版本或 Android 上运行。

[first-read.tsv](first-read.tsv) LF 版 SHA-256：`ae869e877b7ddfaa7cf4b12b8d9ec28b83ac4325409c560cdcae5afdafb1dbbd`。十一列依次为组别、[原发现树编号](discovery.tsv)、规范根、模式、登记观察、调用轨迹、规范键集合原行号、名称集合原行号、结果、按序候选、候选数。计数放在最后一列，以保留目录键尾部的原始空格。

- 每条登记为原名=合成绝对键，叹号表示该规范查询失败；根列叹号表示根查询失败。原始存储拼写按下标模三独立取值，不根据规范键反推。短横表示空集合。模式 R 为首次读取抛错；Y、N、L 分别为正常根列表、null、抛错。D 是首次读取，C 后接零起行号，B 是根规范查询，L 是根列表。
- M：144 个已有快照各用两个合成规范根复验共 288 批；只给定名称的历史输入用失败的路径观察表示，只有路径时使用不会与候选冲突的合成保留名。A：四种树、三种根、逐项名称和路径组合 903 批。D：重复路径和重复主键 216 批。E：四种根情况、四种模式、四种登记组合 64 批。
- 合计 1,471 批、1,985 条给定行、6,334 个外层事件。1,965 次逐行规范查询中有 484 次失败。首次读取抛错 16 批，工作区根规范化和根列表抛错各 12 批。成功 1,431 批，候选 2,248 条；197 批无候选，其中 14 批根列表为 null。
- 成功批次的 1,935 条登记中，根下 1,101、根本身 186、根外 176、未解析 472。按批去重后保留 1,713 个名称、1,247 个成功规范键，其中根下唯一键 955 个。每个候选均断言不拥有目录。

```sh
node --check evidence/verify-first-read.mjs
node evidence/verify-first-read.mjs /path/to/tianxuan-v0.46.0
cargo test --locked --offline --test first_read
cargo test --locked --offline --release --test first_read
```

完整回归、Clippy 与 Android ARM64 库目标核验见 [crate 说明](../README.md)。
