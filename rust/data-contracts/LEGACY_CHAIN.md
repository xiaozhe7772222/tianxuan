# v29 → v30：旧消息的同会话前驱

`legacy_chain::project_29_to_30` 只处理一次完整的合成输入。核对的是 [v0.46.0 / 4fd6a50](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 中 `harness_messages` 到 `harness_entries` 的父链和字段选择，不是数据库迁移工具。没有 SQL 执行、消息正文、序列分配、回写、删除、车道创建、授权、设备或 APK 接线。

## 字段来源

v29 有五个非空字段，另须提供每行独立的原始 rowid。v30 有八个字段，旧迁移只显式投影七个。投影和额外来源记录分开，均不提供 Debug 输出。

|v30 字段|对应来源和本函数边界|
|---|---|
|sequence|自增主键。原语句未指定值，外层未指定次序。本函数不产生此字段。|
|id|v29 id，原表主键和新表唯一索引；借用原 UTF-16 单元。|
|sessionId|v29 sessionId，借用原值，精确相等才允许建立前驱。|
|parentId|同会话严格早于当前行的最大 (createdAt, rowid) 对应的 id；没有前驱时为 NULL，空 ID 不等于 NULL。|
|createdAt|v29 createdAt，保留有符号 64 位。|
|entryType|固定文本 message，不由旧 type 推测。|
|customType|固定 NULL，不填旧 type、角色或空字符串。|
|payloadJson|旧迁移直接传递原值。这里**只**传递合成 `PayloadMarker(u32)`，不接收、打印、解析或核验 JSON 正文，也不解析外部引用。标记不是数据访问能力。|

`LinkedMessage` 另保留 `source_rowid` 和原始 `legacy_type`（UTF-16）。旧迁移没有把旧 type 写入新表，不能声称这些旁证能从迁移后的库恢复。保留原值只为让差异可见，不改变投影。

## 边界与验证

- 先按会话精确分组，再按有符号 (createdAt, rowid) 升序找直接前驱。两项都直接比较，不相减。排序仅用于计算边，不是外层插入顺序；结果只提供按 ID 查询和数量，不提供线性遍历。不得以传入位置、ID、时间或原 rowid 推测 sequence。
- 输入应为完整的合成快照。缺一行就可能改变后续前驱，函数不证明快照完整性或来源。原表主键 id 和 rowid 均应全表唯一；重复任一项时拒绝整批，不释放部分结果。这是防止错误关联的本地约束，不是对损坏数据库行为的预测。
- 不读取或修改其他表，不提供车道、leaf、运行状态、续跑或读写权限。只决定历史关联，既没有验证真实正文，也没有执行旧版测试中的数据库操作。
- 在本 crate 运行 `cargo test --locked --offline --test legacy_chain`。固定夹具覆盖空批、顺序链、同时间的极端 rowid、会话隔离、空 ID、异常来源身份。五行混合样本的 120 种排列按 ID 与独立逐行前驱扫描对照，不依赖外层顺序。

## 固定源码证据

以下 Git blob 均来自上述发布提交，路径相对 `core/database/`：

- `src/main/java/top/wkbin/tianxuan/core/database/DatabaseMigrationsHarness.kt:18–56`：`af12f541f22db3f8991fff862c5e270b97aa7a7c`。同目录 `HarnessEntryEntity.kt:7–27`：`13cb00acf4f224aaae7b8875ced5395a3d42993b`；`MigrationRegistry.kt:19–23`：`d91a2ab2b616d4170b6cf2336b81dba1fdc7f041`。
- `schemas/top.wkbin.tianxuan.core.database.AppDatabase/29.json:277–329`：`03e077369dcc9a0ded0007b1cb2d360c264df302`；`30.json:1172–1259`：`cc5001f5d4ff6b6e786cdaba20bb9bc39359ad12`。
- `src/test/java/top/wkbin/tianxuan/core/database/HarnessMigration29To30Test.kt:61–172`：`1b56ff39d0dd2f6650e2f810ea3e05d0d7aac3d0`。同目录 `FullChainMigrationTest.kt:36–57`：`03a5f7a223b62632f4924137cc19d7eedc214876`。原测试固定样本的查询顺序不能推广为任意输入的外层次序。
