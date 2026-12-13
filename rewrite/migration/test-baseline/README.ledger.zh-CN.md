# v0.46.0 原测试源台账

基线固定为 [4fd6a503b33ec1888824957bfdbbd71735716024](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)，不随 main 漂移。本台账只记录源码身份，**不是应用测试报告**。每行均标为 `migration: unmapped`、`execution: not-run`。

## 逐项追溯

- `test-sources.json` 按 Gradle 和架构规则交叉核对 32 个模块，保留没有本模块测试的项。323 个来源文件记录原始路径、Git blob、所属套件、声明数和展开后的行数。没有测试方法的 FakeLinuxRuntime.kt 作为辅助文件保留。
- `test-cases.jsonl` 每行可用 `suite + path + line + name + sdk` 定位。Kotlin 的 line 指向 @Test 声明，name 保存包名、实际类名和方法名。方法级 SDK 覆盖类级 SDK；未显式指定的记为 null，不臆测默认 SDK。qualifiers、超时、预期异常、GraphicsMode 在原声明存在时记录。
- 迁移映射和执行证据应另建记录，引用基线行、新实现路径、对应测试 ID、执行命令、源码提交、环境与可核查结果。不得用一项“界面打开成功”替代其他行，也不应修改只读基线使待测项消失。

| 范围 | 文件数 | 声明/入口数 | 台账行数 |
|---|---:|---:|---:|
| 单元测试（22 个模块） | 313 | 2,004 | 2,041 |
| 真机隔离 PDF Binder 测试 | 1 | 1 | 1 |
| 冷启动基线采集 | 1 | 1 | 1 |
| 运维 Python 测试及守卫入口 | 6 | 43 | 43 |
| Web Chat TypeScript 测试 | 2 | 4 | 4 |

37 个单元测试方法显式指定 SDK 29、35 两种配置；展开后单元测试条目为 2,041，包括模型目录边界 10 条、崩溃报告 22 条。数量与[原发行页](https://github.com/xiaozhe7772222/tianxuan/releases/tag/v0.46.0)相符，不代表本轮重跑过这些测试。真机、性能和脚本不计入该数。运维项只枚举 test_、assert_ 命名函数和 release_guard_test.py 的 main 过程，不将过程内部各分支虚报为独立运行次数。

## 离线复核

从本目录运行（Node.js 22+、Git；本次用 Node.js 24.24.0）。REPO 指向**已经含有指定标签原始对象的本地 Git 仓库**；INVENTORY 是同一基线已生成的 tracked-paths.json。只读原始 Git 对象，不执行上游代码，不用工作区内容代替缺失对象，不进行懒下载。

```sh
node --test test-ledger.test.mjs
OUT="$(mktemp -d)"
node test-ledger.mjs "$REPO" "$INVENTORY" "$OUT"
cmp test-sources.json "$OUT/test-sources.json"
cmp test-cases.jsonl "$OUT/test-cases.jsonl"
```

脚本固定校验版本提交、Git 树、1,860 对路径与对象 ID、每个所用 blob 的 Git 哈希、模块清单、注解归属和重复身份。扫描器按本标签实际语法编写，不是通用 Kotlin 编译器。更换发行版时要重新核对扫描器与全树，不得只替换哈希。若原对象不全、签名格式异常或同一用例被重复归属，生成应中止并调查。

本轮台账验证：6 项 Node 自检通过，重复生成两次逐字节一致。另用独立文本逐行核对全部 2,043 个 Kotlin 行标识、Python AST 核对 43 个命名入口、TypeScript 原文核对 4 个 test 调用。未执行 Android、Web 或运维原测试。
