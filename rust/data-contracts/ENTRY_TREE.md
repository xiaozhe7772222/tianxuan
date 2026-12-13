# 单会话的消息分支索引

公开基线 [v0.46.0 / 4fd6a50](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)，以下路径相对 `core/database/`：

- `src/main/java/top/wkbin/tianxuan/core/database/EntryTree.kt:5–18`，Git blob `ef9da6fee689af28fb2a14c71bce67519fae20cf`。
- `src/test/java/top/wkbin/tianxuan/core/database/EntryTreeTest.kt:8–32`，Git blob `89f058dd9890074d88cc1b10b2eadc024ca1e777`。

`entry_tree::branch` 是纯合成切片投影。输入每行只含 sessionId、id、parentId，再给一个可空的 leafId；不接正文、数据库、车道、模型运行时或权限。只返回本次切片中从根到叶的行位置，不返回原始记录。索引不是 sequence、rowid、持久化身份或授权；不能用于另一批或重排后的输入。

## 新约束先于旧规则

原函数不读取 sessionId。这里先要求整批的 sessionId 按 UTF-16 码元精确相等。若混合会话，连未选分支、重复 ID 或空叶也不能绕过，统一返回 `MixedSessions`。这是新增隔离约束，不宣称旧实现也会拒绝。单一标签只表示批内一致，不能证明来源、当前所有者或可续跑。

## 空批及单一会话内的旧规则

1. leafId 为 NULL 时返回空列表。空字符串是实际 ID，不当作 NULL。
2. 输入按给定次序建立 ID 索引；与 Kotlin `associateBy` 一样，重复 ID 取后一个位置。这描述独立分支函数处理已给列表的行为，不放宽 `legacy_chain` 对源表主键唯一性的要求。
3. 从指定叶迭代读 parentId，先判重复访问，再查缺失。选中路径重复 ID 为 `Cycle`；缺叶或缺父为 `Missing`。两者都不交付局部路径，也不在错误里回显旧异常包含的私密 ID。不主动检查其他分支的断链或环。
4. 到达 NULL 父时翻转为根到叶。不会按时间、输入位置或 ID 重新排序，也不替调用方指定叶子。

在本 crate 运行 `cargo test --locked --offline --test entry_tree`。测试重现旧分叉和错误场景，覆盖新增隔离约束、4096 个节点的深链，以及由合成旧消息前驱构建的边。另对三行小图做穷举：每行 3 种 ID、5 种父指针，另有 5 种叶选择，共 16,875 组，逐项与独立的反向扫描参考法比较。未执行 Kotlin 或 SQL。
