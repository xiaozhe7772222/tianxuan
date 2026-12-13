# 先核对四个 Kotlin POM

目标：复核 [0.1.10+11 工程离线配置时最先缺少的四个文件](../gradle-offline-proof/README.zh-CN.md)。新检查的本地归档中 **0/4** 能逐字节复用。没有联网、改动本地镜像、重跑 Gradle、生成依赖或启动签名。

## 接收边界

只接受 [pins.tsv](pins.tsv) 列出的 4 个原始 POM，合计 **21,799 字节**。全是 `org.jetbrains.kotlin` 版本 `2.3.20`。每个 SHA-256 在[原镜像账本](../../build-evidence/ide-preview-a2a50c6/mirror.sha256.tsv)中只出现一次，不能从其他坐标按哈希复用。行号从 1 开始，镜像账本无表头，[旧缺件表](../recover-arm64/missing-018.tsv)含表头。

| 构件 | 字节 | 原镜像行 | 旧缺件行 |
| --- | ---: | ---: | ---: |
| kotlin-gradle-plugin | 11,929 | 750 | 40 |
| kotlin-gradle-plugins-bom | 4,606 | 762 | 52 |
| kotlin-sam-with-receiver | 2,963 | 797 | 86 |
| kotlin-stdlib | 2,301 | 892 | 175 |

在这个目录用 Linux / Python 3.11+ 标准库运行。不带参数只对照三份已固定索引，不代表收到文件。测试使用现有 TSV 的真实文件描述符加模拟结果，不制作或冒用 POM，不把合成成功当作实物通过。

```sh
sha256sum -c FILES.sha256
python3 -I -B verify.py
python3 -I -B test_verify.py
```

若以后已获准使用一份**现有、可信、完全离线**的缓存副本，在本地按其布局任选一条。参数须为规范绝对目录，不能含符号链接或尾部斜杠。不传账号、证书、完整用户目录或缓存包。

```sh
python3 -I -B verify.py --layout flat --cache "$FOUR_FILES"
python3 -I -B verify.py --layout maven --cache "$MAVEN_REPOSITORY"
python3 -I -B verify.py --layout gradle --cache "$GRADLE_FILES_2_1"
```

- flat：目录下只查 4 个原文件名。maven：根目录下应为 `org/jetbrains/kotlin/<构件>/2.3.20/<构件>-2.3.20.pom`。gradle：根目录是 `modules-2/files-2.1`，其下只进入 `org.jetbrains.kotlin/<构件>/2.3.20/<哈希目录>`，每个版本最多 64 个十六进制哈希目录。
- 不提取压缩包，不递归遍历缓存，不读取其他依赖、Gradle 设置或认证信息。按目录描述符逐层拒绝符号链接，拒绝多硬链接、非普通文件、重复匹配、尺寸或哈希不符、读取时检测到的元数据变化。Gradle 目录 SHA-1 只核位置，不能代替固定 SHA-256。
- 带缓存参数时退出 0 仅表示四件都匹配，1 表示缺件，2 表示输入被拒。该工具不执行复制。未来如获准导入，需在隔离副本中按 `mirrorPath` 逐个无覆盖写入，并对实际写入字节重新验长与 SHA-256；此处的通过不是之后源文件未被更换的保证。
- 即使四件齐备，仍不能宣称其余缺件不需要，也不能宣称工程已通过配置或有 APK。下一步是独立的受控离线工程配置复验。

## 本地归档检查的范围

[成员检查记录](member-audit.json)对应已核 [恢复布局](../restore-layout/README.zh-CN.md)。没有重新打开旧缺件路径。下列计数是归档检查的冻结摘要，不是接收工具当前扫描的结果。

1. 从原镜像索引扣除旧 374 缺件，只取剩余 242 个 JAR 和 49 个 AAR，分别核对原件长度和 SHA-256。另取恢复工具目录中 Gradle lib 的 332 个、Android SDK 的 21 个、JDK 的 71 个、Flutter bin/cache/artifacts 的 10 个 Java/ZIP 容器，以及应用锁与 Flutter 工具锁共同覆盖的 113 个 Pub 归档（核对锁定 SHA-256）。不读外部用户缓存。
2. 外层 838 项，按 mirror、gradle、android、jdk、flutter、pub 顺序以 SHA-256 去重为 816 份。inventorySha256 是按字典序排列的 `小写摘要 + 两个空格 + 相对恢复根目录的路径 + LF` 共 838 行的 SHA-256。再在内存中检查 87 个嵌套 JAR/AAR/ZIP/JMOD，未解压到磁盘。限定上述后缀、嵌套深度最多 3、嵌套每件最多 128 MiB；此次没有遇到因这些限制或无效 ZIP 而跳过的嵌套候选。
3. 总计 543,872 个非目录、非符号链接的归档成员记录（tar 仅普通文件）。不靠文件名推断。按表中顺序，字节数相同的分别为 4、36、45、56 条；141 条全部逐字节计算 SHA-256，**没有一条匹配**。只说明这批边界内没有可直接接收的副本，不等于其他经授权的历史缓存中不存在。
