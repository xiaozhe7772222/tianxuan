# ARM64 预览恢复：以 01c9836 为准

[固定源码的原始验收点](../../build-attempts/ide-preview-01c9836/README.zh-CN.md)是 **342 项测试与两份 ARM64 中间产物**。此工具不联网取件、不执行 Gradle、不生成签名，也不安装或操作设备。0.1.8 没有可供它验签的 APK。

## 运行边界

Linux、Python 3.11+ 标准库。脚本放在此目录，随 [0.1.0](../../build-evidence/ide-preview-a2a50c6/RECEIPTS.sha256)、[0.1.6](../../build-evidence/ide-preview-a99442f/RECEIPTS.sha256)、[0.1.7](../../build-attempts/ide-preview-9e0f7c0/RECEIPTS.sha256) 和 [0.1.8](../../build-attempts/ide-preview-01c9836/RECEIPTS.sha256) 四套回执使用；若回执另存，在参数末尾指定 `--rewrite "$REWRITE"`，指向包含 build-evidence 和 build-attempts 的目录。不要给工具传凭据。

从本目录运行。REPO 是本地 Git 仓库，需有固定提交和父提交的树；若 146 个文件对象分存在另一离线对象库，给 source 追加 `--objects "$OBJECTS"`。WORK 是自有私有目录，导出和运行子目录必须不存在。SDK 是预先核验并准备好的本地工具根，路径约定见 [layout.json](layout.json)。需要改目录时用 `--layout "$MAP"` 传同名键的 JSON；相对路径相对 SDK，绝对路径也可。脚本不拉取缺失 Git 对象。

```sh
python3 -I -B test_offline.py
python3 -I -B offline.py source --repo "$REPO" --out "$WORK/product"
python3 -I -B offline.py inventory --source "$WORK/product"
python3 -I -B offline.py check-aot --sdk "$SDK"
python3 -I -B offline.py check-sdk --sdk "$SDK"
python3 -I -B offline.py mirror --sdk "$SDK" --source "$WORK/product"
```

- `source` 全量校验双父、四棵树、Git blob、执行位和摘要。输出 src、source.sha256、input-check.json。inventory 核对回执和指定的洁净目录；不将清单视为已安装的工具。
- `check-aot` 对照 [归档版本与 SHA](../../build-attempts/ide-preview-01c9836/pins.json)、固定 Flutter 快照、工具锁、ARM64 工具和 1,185 项外部声明输入。pub-cache 应已离线准备：使用应用和 Flutter 工具的锁；Flutter 工具 package_config 必须已在本机重绑。依赖安装器、源站签名及整个 SDK 未由本脚本审计。
- `check-sdk` 另核对原七份工具归档、40 个 Flutter Gradle 输入及 15 个 SDK 条目。12 项原摘要一致；3 份 XML 用[新摘要与官方字段](../../build-attempts/ide-preview-01c9836/xml-report.json)核对，不能以此断言旧 XML 字节相同。官方 repository2-3.xml 放归档目录；只解析本地文件，不改元数据，不接受许可。
- `mirror` 只读核对原清单 1,095 个固定位置。目录按 google、central、plugin、flutter 四组切分。缺件时正常输出分类，退出 0 仅表示清点成功；应读 missingCount。已存文件若摘要或长度错误则失败。未列出的文件不作为替代件。如关键声明证据本身缺失则停止，不推断依赖图。

## 真正重跑与只读复核不同

```sh
# 新运行：不组包。仅在授权、工具就绪、输出目录全新时执行。
python3 -I -B offline.py aot --sdk "$SDK" --source "$WORK/product" --out "$WORK/new-run"

# 复查原 342 项那一次的本地日志和中间文件；不是对新路径的重跑命令。
python3 -I -B offline.py verify-run --run "$ORIGINAL_RUN"

# 仅当持有原 0.1.6（7）归档时：校验固定摘要、v2 公有证书、ZIP、ELF、包身份与对齐。
python3 -I -B offline.py verify-016 --sdk "$SDK" --apk "$PREVIEW_016"
```

AOT 和 APK 复查命令使用全新进程环境，启动前通过 unshare 隔离网络并核对仅有 lo；缺少隔离能力时停止。AOT 使用单并发测试、临时 Pub 副本和 API 29 ARM64 链接器。先 UI，再应用、诊断与 AOT。检查 319 个原测试和新增 23 项、全部名称、两组静态分析、1,208 项声明输入及 11 个预置文件。不生成 APK。原始日志可能包含临时路径，只保留在本地；verify-run 绑定原运行的日志哈希，不能把重跑日志当作原件。验签正向需要真实的 0.1.6 安装包；模拟输出只测解析器。

## 374 个缺件的证据等级

[逐件快照](missing-018.tsv)对应 0.1.8 本次恢复时点：721 项已验，缺 374 项共 196,779,469 字节（167 POM、137 JAR、70 module）。没有因网络策略限制改用其他下载路径。各文件只列一次。

| scope | 项 | 能确认的事实 |
| --- | ---: | --- |
| flutter-implementation | 5 | Flutter SDK 的 packages/flutter_tools/gradle/build.gradle.kts 第 62、67 行要求 Kotlin Gradle 插件 2.4.10 和序列化 JSON 1.11.0。 |
| plugin-marker | 6 | 应用 settings 第 23 行及 Flutter 插件构建第 11 行对应的 Android/JVM marker 在库内，但其声明的 Kotlin Gradle 插件实现 2.4.20、2.2.20 坐标缺件。 |
| agp-runtime | 14 | AGP 9.3.1 的非测试、非可选 POM 依赖与 runtimeElements 同时列出。 |
| dsl-runtime | 8 | Gradle Kotlin DSL 6.5.7 的同类双重证据。 |
| unproven | 341 | 以上证据未覆盖；不是“可删”或“构建不需要”。 |

前四组共 14 个请求坐标，涉及 33 个缺件、132,931,269 字节。声明必需模块，不代表每个版本、每份元数据或每个变体文件都会入选。未执行 Gradle 解析，没有证明最小下载清单、最终依赖闭包或 APK 收录。动态盘点可反映后来补件，静态快照不随之变更。
