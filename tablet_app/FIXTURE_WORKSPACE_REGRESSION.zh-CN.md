# 0.1.1 隔离示例工作区回归

对象是提交 `895827d5e097f2a771037740a4d1eb7b21cdd9a3` 的 FixtureWorkspace。新增 [15 个单元测试](test/fixture_workspace_regression_test.dart)，未修改主程序、UI 源、原有两项测试或锁文件。此处测试真实的临时文件操作，不是设备回执、完整 IDE 验收或真实工程的持久化承诺。每次 create 都建立新示例，冷启动后恢复上次文本不在当前契约内。

## 独立复核

Linux 云端，Flutter 3.50.3、Dart 3.14.3。使用专属临时目录和仅回环的网络命名空间、已备好的锁文件依赖，不下载包。新测试通过局部 IOOverrides 给每项分配私有目录，只检查自己创建的夹具。暂停点由可观测的暂存文件和同步屏障触发，不用睡眠推断竞争顺序；10 秒超时仅用于防止屏障卡住。

在已经离线准备好依赖的 tablet_app 中复跑：

```sh
dart format --set-exit-if-changed --output=none test/fixture_workspace_regression_test.dart
dart analyze --fatal-infos lib test
flutter --suppress-analytics --no-version-check test --no-pub --concurrency=1 --reporter expanded test
flutter --suppress-analytics --no-version-check test --no-pub --concurrency=1 --reporter expanded --test-randomize-ordering-seed=83501 test/fixture_workspace_regression_test.dart
```

格式无改动，分析无问题。原有 2 项与新增 15 项合跑 17/17 通过；新增 15 项固定乱序复跑 15/15 通过。下表仅核对这 15 项。

| 序号 | 条件 | 观察结果 |
| --- | --- | --- |
| 1 | 暂存文件已写入并 flush，测试替身只让最终 rename 失败 | 原字节与已保存基线不变；草稿、写失败状态、清理暂存、重试成功 |
| 2 | 同路径双快照同时保存；首个写者在暂存后暂停 | 第二个冲突；读者只见旧版，列表不显示暂存，另一路径可保存，首个写者可继续 |
| 3 | 暂存后原文件被另一写者更新 | 检测冲突、不覆盖外部修改、清理后可打开新版再保存 |
| 4 | 暂存后原文件被改成非法 UTF-8 | 返回 nonText，外部字节不变，释放写锁且清理暂存 |
| 5 | 同一示例名和路径的多个实例并发写入 | 独立目录、独立内容，下一次 create 是初始文本 |
| 6 | 已打开目标消失，两次重试 | 控制器报告 writing，不擅自重建，保留草稿与基线；原内容恢复后可保存 |
| 7 | 四字节字符恰好占 4 MiB，追加 1 字节，再保存空稿 | 等于上限可重开，超限拒绝且不改字节，空稿可重开 |
| 8 | 磁盘文件长 4 MiB + 1 且末字节非法 | 打开和旧句柄保存均返回 limit，先校验大小，不覆盖原文件 |
| 9 | 初次检查恰好 4 MiB，在实际读之前再增长 1 字节 | 二次按实读字节拒绝，不漏过边界 |
| 10 | 六类非法 UTF-8 内容 | 不生成替换文本，不允许旧快照覆盖，恢复原数据后可重试 |
| 11 | 五组未配对 UTF-16 代理项 | nonText，原字节不变，句柄可继续处理合法文本 |
| 12 | 空文件名、绝对路径、盘符、空段、点段、反斜线及全部 C0 与 DEL 字符 | 在文件宿主边界拒绝非法路径 |
| 13 | 文件别名、目录中间链接和悬空链接 | 不显示链接；打开或遍历受拒 |
| 14 | 打开后改成指向同内容夹具文件的链接 | 无法重定向写入，目标不变，恢复普通文件后可重试 |
| 15 | 1,000 与 1,001 个可见项，另含链接和隐藏暂存 | 精确截断标志、排序和去重，通过上限不假定省略哪个文件 |

## 两项另行复现的缺口（不是上表的通过项）

1. 保存以 U+FEFF 开头、随后为 abc 的字符串。保存返回 4 个 UTF-16 码元，立即重开只剩 3 个，使用返回句柄再次保存时误报 conflict。当前 UTF-8 解码会消去开头 BOM；修复前不能宣称这类文本无损往返。
2. 先获得两个 A 快照，第二个依次保存 B、A，再让首个快照提交。它能写入，未按版本报冲突。当前实现比较文本而非每次提交的身份；不能把不同内容的顺序冲突测试外推到 A → B → A。

上述两项单独的诊断按更强的期望执行，结果为 0/2；没有修改实现或改低期望把它们算作通过。尚未证明其他进程在最终复核与替换之间修改文件时的原子比较交换、突然断电、真实外部存储、权限代理、冷启动恢复、Android 文件系统或真机行为。

两项待修期望单独保存在 [diagnostics/fixture_behavior_test.dart](diagnostics/fixture_behavior_test.dart)，没有放进常规 test/。在相同的隔离环境执行下行可正面复现，基准快照预期非零退出。修复时应保留断言并重新检查，不要以跳过或放宽期望消除失败。

```sh
flutter --suppress-analytics --no-version-check test --no-pub --concurrency=1 --reporter expanded diagnostics/fixture_behavior_test.dart
```

## 后续修复 1：保留开头的 U+FEFF

此节基于测试提交 `6bc166c24bd74906e4a46a766691478367f88990`，不属于已打包的 0.1.2。以上 0.1.1 结果是历史基线。

Dart 的严格 UTF-8 解码会消费一个开头的 EF BB BF。示例工作区使用文本作为快照，故在严格解码成功后按实际字节补回一个 U+FEFF，不改变其他位置的字符，也不额外添加标记。这样重开、继续写入、保存前和替换前的文本核对都能看到原内容。首字符也计入 4 MiB 上限。

新增四项常规测试：单独、重复、内嵌标记及正常文本的连续字节往返；暂存后只添加或移除开头标记的外部冲突；包含标记的 4 MiB 与多 1 字节；不完整标记及标记后的损坏输入。修复前 1/4 通过，失败项分别为重开丢字符、外部改动失守和边界文本不等；修复后 4/4 通过。普通全套及乱序种子 83501 的全套各 21/21，`dart analyze --fatal-infos lib test diagnostics` 无问题。原始诊断未改断言，1/2 通过；A → B → A 在本步仍失败。

## 后续修复 2：同一实例的旧句柄

此节基于修复 1 的提交 `1a54baf64ee59089a23942008c90dfb2f21c6fd1`，同样不属于已打包的 0.1.2。FixtureWorkspace 按实例和相对路径记录最新一次成功替换的身份，初始为 null。句柄持有读取时的身份；同路径进入写操作前必须匹配，并继续实行同路径互斥和两次磁盘文本复核。只有 rename 成功才更新身份，包括内容不变的替换。若实际读取期间发生同路径提交，打开返回 conflict，不能把旧字节贴上新身份。

新增四项测试在修复前为 0/4，修复后 4/4：同路径 A → B → A 拒绝各旧句柄而新句柄仍可用；相同字节的成功替换只影响该路径；借助真实读取后的暂停点复现读取跨越两次提交；编辑器在冲突时保留基线、未保存草稿和可见错误。原有外部修改、非法字节、失败后重试、并发与实例隔离等测试继续通过。普通全套和乱序全套各 25/25；原独立诊断文件没有改动，2/2 通过。两组测试可单独复跑：

```sh
dart analyze --fatal-infos lib test diagnostics
flutter --suppress-analytics --no-version-check test --no-pub --concurrency=1 --reporter expanded test
flutter --suppress-analytics --no-version-check test --no-pub --concurrency=1 --reporter expanded --test-randomize-ordering-seed=83501 test
flutter --suppress-analytics --no-version-check test --no-pub --concurrency=1 --reporter expanded diagnostics/fixture_behavior_test.dart
```

边界：身份仅覆盖该 FixtureWorkspace 实例自己完成的提交；其他实例、其他进程、应用重启、异路径别名、外部写入后恢复相同字节不共享这份记录。两次磁盘核对用于保护可见的外部变化，仍不保证最后一次核对到 rename 之间的跨进程原子比较交换。没有改变临时目录语义，也没有测试真实项目、宿主权限或设备。
