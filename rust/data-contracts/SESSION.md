# 会话表：一条完整合成行的兼容映射

`session::map_session` 对应 [v0.46.0 / 4fd6a50](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 的 `harness_sessions`，不是终端会话、消息或模型档案。只接受调用方给出的布局和带列名的完整合成行。没有读库、SQL 执行、迁移、持久化、权限决策、UI 或 APK 接线。

## 版本和列

核对 `core/database/schemas/top.wkbin.tianxuan.core.database.AppDatabase/{27..57}.json`，表定义按完整实体对象分为四组。A = 27–38（8 列），B = 39–52（9 列），C = 53–56（10 列），D = 57（14 列）。各版本均以 id 为主键，updatedAt 索引非唯一。另有 52 开发中间版：只在会话表已观察到 runMode 列时用 `V52WithRunMode`，不能从另一张表或漏选的行推断。若布局不明应停止，不尝试多种布局直到成功。

|源码列|Rust 字段|已存类型|最早组及更旧形态的处理|
|---|---|---|---|
|id|id|TEXT|A，必需|
|title|title|TEXT|A，必需，保留空白|
|createdAt|created_at|INTEGER / i64|A，必需|
|updatedAt|updated_at|INTEGER / i64|A，必需，独立于创建时间|
|modelId|model_id|TEXT 可空|A，NULL 不解析为当前模型|
|modelVariant|model_variant|TEXT 可空|B，旧版补 NULL，新增列没有显式默认子句|
|workspace|workspace|TEXT|A，必需，不解析路径|
|projectType|project_type|TEXT|A，必需，不自动探测|
|approvalMode|approval_mode|TEXT|A，必需，不解析为权限|
|runMode|run_mode|TEXT|C 或指定的 52 中间版，其余更早布局补 build|
|parentSessionId|parent_session_id|TEXT 可空|D，旧版补 NULL|
|isSeeded|is_seeded|INTEGER / bool|D，旧版补 0|
|origin|origin|TEXT 可空|D，旧版补 NULL|
|delegationDepth|delegation_depth|INTEGER / i32 可空|D，旧版补 NULL，不改为 0|

六个后增字段用 `Sourced::Added` 与 `Stored` 区分来源。布局已有的可空列也必须出现：存储 NULL 不是缺列。按精确列名匹配，不依赖列序（38→39 追加的 modelVariant 可能不在新建表中的位置）。未知版本、未知列、重复、布局与列不符、必填 NULL、存储类型不符均整行报错，不返回半行。对非 0/1 布尔值或超出 Int 范围的深度拒绝转换，是避免静默损失的读取保护，不声称旧 Room 会作相同拒绝。其他可表示的值按原样保存，不校正时间顺序、模式、深度或 ID，也不验证跨行引用。

文本借用调用方已提供的 UTF-16 码元，不作截断、替换、去空白或大小写转换。这不验证宿主在此前解码是否无损，也不证明来源和布局可信。标题、时间、ID、项目路径、模型绑定及谱系都可能敏感；行和值不实现 Debug，错误只带固定列名或类别。历史模式、分叉来源、工作区字符串都不授予访问、续跑或写入权限。失败时保留原记录供调用方处理，不可用默认行覆盖或据此跳过数据。

## 源码证据

以下为该发布提交中的 Git blob。静态核对，不执行旧应用或其迁移测试。

- `core/database/src/main/java/top/wkbin/tianxuan/core/database/`：
  - `AppDatabase.kt:14,23,58,66`：`e7250d9e99258b072ac5be04a59aaa50ab3a9e28`。
  - `MigrationRegistry.kt:19–59`：`d91a2ab2b616d4170b6cf2336b81dba1fdc7f041`；仅支持 27 起的登记链。
  - `HarnessSessionEntity.kt:16–52,57–103`：`7cc79dafdc5011818d1474da3e96c104226f27d9`。
  - `DatabaseMigrations.kt:102–106,335–367`：`3f99dfbd5495e8686632c17b009428f321bc0ac4`；52→53 对两张表分别检查列是否存在，绝不以默认值覆盖已有 plan。
  - `SessionLineageMigrations.kt:15–25`：`861e7c90822f001b86f26149d38514ca6cba67a5`。
- 上述导出目录 `57.json:277–381`：`843630a285625d9e5725470279211763111024dc`。同包测试 `RunModeMigration52To53Test.kt`：`759004e126f2728ba72db578a823bdda89c6a502`，记录含 runMode 的中间版。
- DAO 的 observeAll 只按 updatedAt 倒序，无次序键；listAll 无排序；countInRange 用 createdAt 左闭右开、起止可空。改名、切换模式或模型也可改变 updatedAt，不能据此推断最后消息时间。抽屉显示时才做空标题替换和更新时间格式化（`SessionDrawerItem.kt:62–73,92,101`，`cc28fd501e11ff3881a2a6f82d1e38fb08701181`）。这些列表、查询和展示行为不是本单行函数的一部分。

在本 crate 运行 `cargo test --locked --offline --test session`。固定合成样本覆盖全部导出版本、52 中间版、完整字段及异常边界，不使用数据库或用户记录。

## 已映射行的三种合成批次读法

依据上述 `HarnessSessionEntity.kt:57–58,87–91`；同包 `PersistenceRepositories.kt:199–212`（Git blob `fdad250f3443d59d46b2cb8b7580da1f9f0bc5a1`）原样转交 DAO。只接受已经映射的行切片，不接收外部数据、不打开数据库，也不创建订阅。

- `list_all` 借用输入切片，不做排序。原查询无 ORDER BY，输入顺序不代表插入顺序或下次读取次序。
- `observe_all` 模拟一次发射，只对行引用按 updatedAt 降序排序。相同值沿用本次合成输入的相对顺序，不建立 ID 或 createdAt 次序键，也不声称数据库保证同序。原始行不移动、不复制，不排除空标题、分叉或有工作区的行。
- `count_in_range` 仅比较 createdAt，起点含、终点不含，任一缺失则该侧不限；两界相同或反向时为 0。使用有符号 64 位直接比较，结果超 Kotlin Int 时明确报错；此保护不推断旧版驱动在溢出时的行为。

固定夹具见 `cargo test --locked --offline --test session_queries`，计数宽度边界另见 `cargo test --locked --offline --lib`。这里没有 Flow 更新、跨批次一致性、真实数据读取、用户授权、展示格式化或分区逻辑。

## 谱系：按 ID 查四列，按父 ID 查直接子行

依据同一 `HarnessSessionEntity.kt:93–99,105–111`。这两项是 DAO 查询，不在该版 `HarnessSessionRepository` 的转交列表内。输入是已映射、主键唯一的合成批次，函数不验证全表主键、引用完整性或数据库编码。

- `find_lineage` 按原始 ID 的 UTF-16 单元相等查首个匹配（LIMIT 1）。未找到返回 None，已找到但谱系为空仍是 Some。只借用 parentSessionId、isSeeded、origin、delegationDepth，沿用映射层的 Stored/Added 来源，不把来源标签当成旧表的额外列。
- `find_children` 只要求 parentSessionId 非 NULL 且与给定 ID 精确相等。空字符串与 NULL 分离，不去空白或折叠大小写。不关联父表、不要求父行存在，不按来源、深度或继承标记过滤。返回完整子行的引用，按 createdAt 有符号升序；并列时本地保留输入顺序，原查询没有次序键。
- 只读一次直接关系。不会遍历后代、修复循环、写回谱系或据此推断可续跑、委派预算和操作权限。四列也可能暴露私密关系，不打印或导出。

固定合成夹具：`cargo test --locked --offline --test session_lineage`。

## 按 ID 读取与恢复候选不是同一个动作

- `find_by_id` 对应 `HarnessSessionEntity.kt:60–61` 和 `PersistenceRepositories.kt:201`。在主键唯一的合成批次中按精确 ID 查找，找到时借用整行，未找到只返回 None，不选替代行。
- `restore_candidate` 只对应 `feature/chat/src/main/java/top/wkbin/tianxuan/ui/chat/ChatViewModel.kt:877–881`（Git blob `944791e7beac6dab1f6af16c3f848d132c2f58f7`）的候选选择。调用方传入一次已成功取得的首批行引用和一个合成首选 ID。旧版 owner 是非空类型 String（同目录 `SessionComposerDrafts.kt:23–24,85`，`f4e761ef724a215198a5c829daea885289a77f47`），并不排除空字符串。按原始 UTF-16 单元精确匹配；未匹配则取已给首批第一行，不重新排序或增加次序键。只返回行上的 ID 借用，不返回首选参数的副本。
- 仅成功取得的空批次返回无候选。上游未发射、失败或取消不等于空批次，不能据此创建新会话。本函数不读取草稿、启动导航、创建或加载会话，不证明候选仍存在或获准使用。

固定合成夹具：`cargo test --locked --offline --test session_candidate`。
