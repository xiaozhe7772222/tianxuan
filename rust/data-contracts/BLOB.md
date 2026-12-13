# 会话大载荷的纯决策边界

依据 [HarnessBlobStore.kt](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/src/main/java/top/wkbin/tianxuan/core/database/HarnessBlobStore.kt#L26-L75) 与 [HarnessRuntimeRepository.kt](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/core/database/src/main/java/top/wkbin/tianxuan/core/database/HarnessRuntimeRepository.kt#L83-L98)，2026-12-13 增加 Rust 决策层。

1. 对合法 Unicode 标量组成的 UTF-8 字符串，按 Kotlin 的 UTF-16 码元数判断，49,152 及以上才请求外置。不是 48 KiB UTF-8 字节，也不是字符或字形数。未配对代理项不能以 Rust str 表示；桥接层需要在转换前另行处理，不能静默替换。
2. 仅产生相对路径候选。文件名保留英文字母、数字、点、连字符和下划线，其他 Unicode 标量替换为下划线。不同 ID 可归一化为相同路径。候选不证明所有权，不应直接覆盖。宿主需确认私有目录、无链接跳转、归属和无冲突，再把完整 UTF-8 写入成功回执交给 WritePlan。写失败按旧规则返回原文；是否允许大行回写须由实际存储层判定。
3. 读取不到或无法核验时原样保留指针，不能把它当成功还原的 JSON，更不能用空文本覆盖。合法的空文件与文件缺失不同。
4. **相对旧版有明确的收紧**：不为歧义目录或空条目 ID 生成目标；仅提供匹配当前行归一化 ID 的候选。旧版仅检查前缀，异名、外来、异常指针现保留原值并标明待复核，不自动解引用。迁移时不可因待复核就清理旧文件。

运行 `cargo test --locked --offline --test blob`。未做文件读写、删除、Room 事务、Android 路径及厂商行为验证。
