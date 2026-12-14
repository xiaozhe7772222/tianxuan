# 旧工程显示类型：显式标记、结构回退和短路

本步只转写 `WorkspaceManager.detectProjectType`。输入为合成观察值，输出为 `ProjectType` 与命中依据，或旧流程抛错的查询位置。**显示类型不是项目身份，也不是安全、可见性或操作许可。** 不接收目录路径，不查询目录、数据库或设备，不解包，不运行工程内容，不改标记，不产生创建或登记计划。

## 边界和源码

原版 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)，见 [Git blob 锁](contract.json)：

- WorkspaceManager.kt `baf1abe5b45cf128c7129cf8973d58c9835b7173`：34–47 四个类型，546–560 从登记行转换，563–577 结构回退，718–721 精确匹配枚举。此处不转换其他工程字段，尤其不实现 579–601 的包名探测。
- WorkspaceProjectIndex.kt `c2ad8059325b70531e9c348dc9ef7f6d697e2cc9`：11、14、59–77 标记的读取边界与首个同名字段。不能把普通 File.exists 或 File.isFile 当作已验证的根内、不跟随链接的读取权限。
- WorkspaceManagerTest.kt `f5a7bce536590c7dbb5873b4ee9e86efd040ff44`：426–449 显式 ANDROID 不需要对应结构；514–529 存档的 GENERAL 在有 pubspec.yaml 时仍然胜出，恢复索引后不变。
- 与第 19 步 `2ada40156b5a06daec84f8ae7c540b5350dd4a43` 的 50 个 crate 文件逐一核对后另建副本。复用已有 ProjectType、MetadataProbe 和 recognized_type，不另造枚举和字段读取器。[发现](DISCOVERY.md)判断 type 字段是否存在；[登记对账](RECONCILIATION.md)报告字段冲突；这两者都不执行本步的类型回退。

## 输入、观察顺序和返回值

`detection::detect_project_type` 接收 `Observations`。调用位置在旧版检查目录及未完成导入之后，不可用这里的空列表语义代替那道检查。结构观察只复述已有查询返回值，按原顺序短路，第一个匹配决定显示类型。未命中的后续观察不会改变结果，即使它们标记为异常。

| 顺序 | 输入与旧查询 | 命中条件和返回值 |
|---|---|---|
| M | metadata | 仅接受已有的有界、安全探测。无可用值为 None。精确匹配 ANDROID、FLUTTER、REVERSE 或 GENERAL 时直接返回，依据 Metadata。其他字段都不参与。首个 type 为空、未知或大小写不同都会继续回退，不搜索第二个 type。 |
| P | pubspec_yaml_exists | pubspec.yaml 存在即为 FLUTTER。 |
| S、A、B | settings_gradle_kts_exists、app_build_gradle_kts_exists、build_gradle_exists | 依次检查 settings.gradle.kts、app/build.gradle.kts、build.gradle 的存在性；任一为真即 ANDROID。这里没有独立的 settings.gradle、根 build.gradle.kts 或 app/build.gradle 条件。P、S、A、B 均不是 isFile 判定。 |
| I | apk_info_properties_is_file | apk-info.properties 的 isFile 为真即 REVERSE。 |
| R、rN | root_children | 只按根列表原顺序查看直接子项。先查第 N 项 isFile，真时才检查最后一个点之后的扩展名。与 apk 忽略大小写相等即 REVERSE；无点的 apk 不算，.apk 算。 |
| D、U、uN | unpacked_is_directory、unpacked_children | unpacked 必须是目录。只看该目录的直接子项，先查 isFile，再要求名称以 classes 起始、末扩展名精确为 dex，命中即 REVERSE。前缀和扩展名均区分大小写；中间不要求是数字，classes.foo.dex 也能命中。 |
| 无匹配 | 无 | GENERAL，依据 Fallback。与显式 GENERAL 分开。 |

结构命中依据为 Structure(Query)，N 是所在列表的零起始序号。Child::new 仅表示单个合成名称，拒绝空、点、双点、斜杠或 NUL，不规范化、替换或挪动目录；Android 下反斜线不是分隔符。名称只接受可表示为 Rust str 的 Unicode，不声称能无损恢复原始目录项字节。文件查询值 Check::No、Yes、Threw 区分假、真和异常。Listing::Null 等价于旧函数 listFiles().orEmpty() 的空列表效果；Listing::Threw 或被访问的 Check::Threw 直接返回 Err(Query)，不擅自当作 GENERAL。标记探测自身的读取异常旧版已经转为 null，与这里的结构查询异常不同。旧版列表转换的 runCatching 可进一步省略出错行，其他调用方也可能返回 IO 错误，这些外层处理不在本步内。

## 合成对照

离线 Kotlin 2.3.20 / JRE 21 原样摘取 WorkspaceManager.kt 34–47、563–577、718–721 及 WorkspaceProjectIndex.kt 11、14、75–77。用固定的内存观察值替代目录、读取和查询；仅用 java.io.File(合成单名).extension 做无 IO 的名称拆分，没有打开文件或实例化 Android 工程。

[检测轨迹](detection.tsv) 的 LF 版本 SHA-256：`2b8ddfa74ce69cc043bf9ce363a9a5824b1721f1fa230ad44c82a7f1c218807a`。

- marker 是合成文本，短横线表示不存在，感叹号表示无可用探测结果。flags 按 P、S、A、B、I、D 排列，0、1、! 分别为假、真、抛异常。root 与 unpacked 中的 -、[]、! 分别为 null、空列表和查询抛错，其他值以逗号分隔，每项首字符为 isFile 的 0、1 或 !，其后为名称。夹具用反斜线编码回车、换行、制表符、BOM 和特殊空白。trace 是原查询次序，result 是原类型或 ! 加抛错点。
- 6 个标记状态 × 128 种结构组合，加 182 个后缀、文件种类、字段、列表和异常用例，共 950 组、2,803 次观察：ANDROID 244、FLUTTER 267、REVERSE 171、GENERAL 251、查询异常 17。Node 独立按源码顺序校验结果及轨迹。Rust 对照全部结果，额外逐个注入 8,544 个可能查询故障，再同时置错 1,421 对相邻查询，验证原顺序、短路和首个错误。
- Kotlin 的忽略大小写不止 ASCII。对 apk 三个位置分别代入所有 65,536 个 UTF-16 码元，196,608 次探测，命中集合依次为 A/a、P/p、K/k/K（U+212A）。Node 用 Unicode 忽略大小写独立复验。Rust 对可表示为合法单名的 190,458 个 BMP 替换逐项比对；每个位置排除 2,048 个代理码元和 NUL、斜杠。此处记录的是锁定 JVM 对照，不声称已在 Android 设备实测。

```sh
node --check evidence/verify-detection.mjs
node evidence/verify-detection.mjs /path/to/tianxuan-v0.46.0
cargo test --locked --offline --test detection
cargo test --locked --offline --release --test detection
```

完整回归与 ARM64 库核验见 [crate 说明](../README.md)。
