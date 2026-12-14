# 项目标记 JVM 对照

**字段。** 在隔离临时目录编译 v0.46.0 未改动的 WorkspaceProjectIndex、WorkspaceArchive 和 SafeFileTree。临时调用程序将每个合成输入写到临时标记文件，逐个调用 `WorkspaceProjectIndex.field` 读取 name、type、source、importedAt。24 行共 96 个期望值来自实际 JVM 返回内容，不是 Rust 自己生成。调用器另对全部 4 项类型 × 3 项来源检查原版 `write` 的完整输出和时钟区间，并独立核对 `unlink`。Rust 测试固定有符号时间边界，时间值本身不是可恢复的旧项目身份。

[metadata.tsv](metadata.tsv) 使用 UTF-8 十六进制表示输入正文。如 prefixUtf16Units 为 n > 0，在正文前加 n−1 个 “中” 和一个 LF，避免复制大段填充。四个输出字段以每个 UTF-16 码元四位十六进制表示；`-` 表示缺失，`~` 表示已找到但去空白后为空。原版探测在 8,192 处截断时可能只留下代理对前半个码元，不能简单用 UTF-8 字节数、Unicode 标量数或有损字符串替换。固定 LF 文件 SHA-256 为 `3a64e51471d3daeebb20e7e3086cf27c408c021a8574f0b3d377327c47ef8d49`。

**名称分类。** 取同一标签 WorkspaceManager.kt 第 936–940 行的 `isValidProjectName` 及第 950 行长度常量，原样独立编译该方法，不运行 Android Manager。Kotlin 2.4.21、JRE 21 上对 0 至 65535 的每个 JVM Char 各执行单字符名称和 “A” 加该字符一次，核实首位接受集与后续额外允许的点、短横线、下划线。单字符表按顺序每项用 1 或 0 字节表示，49,335 项为 1，压缩成 [401 个连续区间](../src/name_units.rs)。全表 SHA-256 为 `295aebe50779cddc324956cf6e315fd191185a4800d16276ca8837008d1af627`。使用 UTF-16 码元判定，不用 Rust 覆盖面更宽的 Unicode 字母数字判断；单个补充平面字符由两个代理项组成，因此不能作为旧版项目名。

`verify-marker.mjs` 重新校验 20 个公开 Git blob，独立重算 96 个字段，展开并核对 65,536 字节分类表；它不调用 JVM，也不需要原版的构建依赖。所有临时 JVM 文件均留在云端测试隔离区。**边界**：不同 Android 版本可能采用不同 Unicode 数据，本表证明的是同一源码在 JRE 21 下的分类，不是未测平板的实测结果。畸形原始 UTF-8 的 Reader 替换规则和文件系统操作仍属于宿主接入测试。
