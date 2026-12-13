# 工程包名：复现首个匹配，只作显示

`package_label::extract_package_name` 复用[显示类型](DETECTION.md)中的 ProjectType 和 Check，仅接收明确传入的内存文本与存在性观察。**返回的是不可信显示标签，不是经过验证的应用身份。** 注释、变量、无效名称、换行、NUL 及不成对代理项都可能出现在结果里。不得将它用于选定应用、权限判断、命令参数、文件定位或执行。这里不读取目录，不解释脚本、不分析 APK，不接 Room、设备或网络。

## 范围与边界

[固定版本 v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)，[源码锁](contract.json)：

- WorkspaceManager.kt，Git blob `baf1abe5b45cf128c7129cf8973d58c9835b7173`。第 546–560 行先取显示类型，再调用 579–601 行的 extractPackageName。本步只实现后者，不重新识别类型，不转换整条登记记录，不处理 sizeBytes 或 linuxPath。
- WorkspaceProjectIndex.kt，Git blob `c2ad8059325b70531e9c348dc9ef7f6d697e2cc9`。第 13、59–73 行的默认探测上限是 256 × 1024 个 **UTF-16 码元**，不是 8,192 的元数据标记上限，也不是字节上限。原版只尝试探测不跟随链接的普通文件，要求规范路径位于项目内，读取失败返回 null。这里没有实现宿主路径验证和解码；不可将未经这些检查的输入视为安全文件。
- 对照上一步 `ee513f4004b7b2d8af18442b1c5465a6d43042ad` 的 55 个 crate 文件后另建副本。新增的是文件选择和文本匹配，不复制结构检查或类型枚举。

`TextProbe::from_text` 按有效 UTF-8 文本得到有界 UTF-16 前缀。正常 UTF-8 字节数不少于 UTF-16 码元数。`from_utf16` 还可独立输入虚拟文件上报的有符号字节长度：将该值限制到 1 至 262,144，最多保留这么多**码元**，实际较短不补齐。这对应旧版以文件长度限制字符缓冲容量的行为。到上限可能正好截断代理对，返回借用码元片段，不插入替代字符。传入的内容代表读取到的前缀；打不开、不安全或抛错的探测给 None，不猜测后面的内容。

## 文件选择和匹配

旧函数使用不锚定、区分大小写的首次正则匹配。Rust 按相同顺序扫描有界码元，无外部依赖。Status 区分 General、Missing、ExistsThrew、NoProbe、NoMatch、Matched。前三类不探测文本；无有效匹配和查询异常均按旧版返回空值。命中时附加来源和第一个匹配键的零基 UTF-16 偏移；这是诊断，不是旧版新增的持久化字段。

| 类型 | 原观察顺序 | 首次匹配语义 |
|---|---|---|
| ANDROID | app/build.gradle.kts 存在则选它，仅在不存在时查询 app/build.gradle。存在但探测不可用、内容无匹配或存在性查询抛异常都不会改选另一个文件。 | 在文本中按出现次序查 namespace 或 applicationId，不优先挑某个键。等号两侧允许正则空白；值由单或双引号包住，至少一个非引号码元。开、闭引号可以不同；内容能跨行，不解转义、不 trim。没有等号的 Groovy 写法不会命中。 |
| FLUTTER | 仅在 pubspec.yaml 的 exists 为真时探测。 | 查 name:，跳过正则空白后取连续的 ASCII 字母、数字、下划线，至少一个。username: 也可能命中。点、短横线或非 ASCII 会截断，带引号不按 YAML 解析。 |
| REVERSE | 直接探测 apk-info.properties，不另查 exists。 | 查 packageName、可选正则空白、等号、贪婪正则空白及至少一个非行结束字符，最后按 Kotlin trim。保留引号、注释和额外等号。空白可跨行；若后面没有可匹配字符，正则可能回退一个空白供捕获并 trim 为空，不再寻找下一处。 |
| GENERAL | 不查询任何文本。 | 固定为空，即使其他结构线索和文本同时齐全。 |

此次参照为 Kotlin 2.3.20 / JRE 21。默认正则空白是 U+0009 至 U+000D 和 U+0020；点号排除 LF、CR、U+0085、U+2028、U+2029。Kotlin trim 的空白集合不同，直接复用既有实现。不能将 JavaScript 或 Rust 的默认空白类当成它们。尚未在 Android 正则实现或真实设备上核对差异。

## 合成证据

在独立内存替身中原样执行 WorkspaceManager.kt 第 34–47、579–601 行。File 只接收预设结果；WorkspaceProjectIndex.kt 第 13、60、64–73 行使用 StringReader 代替系统输入，复现容量、短读及截断。未打开工程文件或执行脚本。离线 Kotlin 产生的 [package-label.tsv](package-label.tsv) 固定 LF 版 SHA-256：`9ecbd0fe8e10dc3e8986303b29911e915106f21d34e3330c5d8cb4a923c2a52e`。

- 前五列依次为类型、KTS、Groovy、YAML、APK 信息。短横线表示不存在，感叹号是存在性检查抛错，问号是无可用探测，点是无匹配的 other。k、g、y、i 分别为最小命中样例，返回 K、G、Y、I。其他文本用 `@前缀数:上报长度:码元十六进制`，前缀是重复的 x，下划线长度为默认 UTF-8 字节数。每个码元用四位十六进制编码，保留不成对代理项。
- trace 里的大写 K、G、Y 是三次可能的存在性判断，小写 k、g、y、i 是对应文本探测。labelHex 为输出码元。后两列的短横线分别表示无观察、空结果。
- 4 种类型 × 5 种 KTS × 5 种 Groovy × 5 种 YAML × 3 种 APK 信息，共 1,500 组选择组合。另有 284 组原文、空白、截断和长度边界，合计 1,784 组、2,194 次观察。ANDROID 486 组、FLUTTER 435 组、REVERSE 488 组、GENERAL 375 组；其中非空结果分别为 169、123、219、0。Node 独立复算原始轨迹及全部码元，Rust 逐组核对选中来源与值。
- 对所有 65,536 个 UTF-16 码元分别核对正则空白、点号、Flutter ASCII 集合和 Kotlin trim。另测 KTS 不回退、空值与未匹配的区别、码元偏移、旧显示类型传递、半个代理对及多种长度边界。

```sh
node --check evidence/verify-package-label.mjs
node evidence/verify-package-label.mjs /path/to/tianxuan-v0.46.0
cargo test --locked --offline --test package_label
cargo test --locked --offline --release --test package_label
```

完整离线回归及 ARM64 库验证参见 [crate 说明](../README.md)。
