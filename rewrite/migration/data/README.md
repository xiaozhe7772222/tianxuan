# 天玄 0.46.0 数据契约：迁移前基线

固定正式发行 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/releases/tag/v0.46.0)，提交 [4fd6a503b33ec1888824957bfdbbd71735716024](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)。这是**旧版数据契约和离线校验工具**，不是已移植的存储层。没有读取任何真实数据、密钥或设备。无需联网运行、安装依赖或连接 Android。

## 复现

在本目录使用 Node.js 24（实测 24.24.0；内置 SQLite 3.54.1）。参数为上述提交的**干净源码目录**，不是应用数据目录。文件按 Git 原始字节核验，Windows 请勿在检出时自动转 CRLF。

```sh
node --check probe.mjs
node probe.mjs /path/to/tianxuan-4fd6a50
```

默认只读：检查 85 个锁定文件的 SHA-256，重新生成内存结果，逐字比对两个 JSON。仅维护基线时显式加 `--write` 覆盖本目录的 `baseline.json`、`replay-results.json`，不写源目录。程序不会下载或执行源码中的构建任务，不接收数据库路径，只在 SQLite `:memory:` 运行已核对的建表和迁移 SQL。

- `source-lock.json`：本次取证的源路径和内容散列，不是整个仓库的文件清单。
- `baseline.json`：Room 版本、快照标识、迁移来源及 SQL 摘要，现版每张表的每列、主键、索引、外键；DataStore 键、类型、源码位置；模型导入导出字段和辅助格式。SQL 默认值为字符串，JSON 的 null 表示没有声明 SQL 默认值；字符串 "NULL"、"null" 和空串默认值不可互换。DataStore 的 89 个字面键和 13 个动态模板不是实际存储的键数。模板保留 Kotlin 插值原文。
- `replay-results.json`：各历史起点的字段校验计数、额外默认值及物理列序差异，另含当前版本新建对照。内容是合成试验结果，不含应用数据。

## 实测范围与迁移约束

1. 归档包含 16 至 57 共 42 版 Room 快照，注册链仅覆盖 27 至 57。不得根据快照存在就承诺 16 至 26 可升级，也不得把太墟 54 及后续同号数据库当作天玄。不得以删库重建处理失败。
2. 从 27 至 56 的每个起点回放至 57，另有直接新建 57 的对照。提取 30 个迁移中的 121 句 SQL，显式模拟 45 版重复列保护和 52 版 runMode 检查。每个起点做两遍，分别填充全部字段、把所有可空字段设为 SQL NULL。每表一条存储层哨兵记录，共核验 16,424 个字段值（重复计入不同起点和两遍），并核验 39 表、371 列、25 个声明默认值、33 个显式索引、3 个外键、完整性及外键检查。旧消息的 type 按原迁移转换成 entryType=message，另以四条合成消息校验时间戳相同时的顺序、会话隔离和延迟建车道。
3. **不要依赖物理列序或省略必填字段。** 27 升至 57 后，六张表的列序不同于新建库，额外保留 31 个 SQL 默认值。对 kb_documents 仅写 id/name/createdAt/updatedAt，53 升级库成功，新建 57 因缺 source 拒绝。应按列名映射，显式提供写入值，不能只比 DDL 文本或版本号。
4. 哨兵检验的是字段存储，不模拟完整业务对象、有效令牌、真实工作流或已有用户数据。这里没有运行 Room、DataStore、Keystore、Android 安装升级、JNI 或 Rust；不是实体平板或新实现验收。历史数据分支、文件一致性、损坏恢复、进程中断及授权边界仍需单独验证。

[迁移注册表](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/src/main/java/top/wkbin/tianxuan/core/database/MigrationRegistry.kt) · [Room 57](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/schemas/top.wkbin.tianxuan.core.database.AppDatabase/57.json) · [存储边界](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/docs/STORAGE_MANAGEMENT.md) · [版本分叉](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/docs/TAIXU_LINEAGE.md)
