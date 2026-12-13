# 0.1.4 组包前源码核对

只回答一个问题：**准备编译的洁净源码，是否逐个文件等于冻结的 0.1.4，且完整纳入指定两次独立审阅？** 不调用 Flutter、Gradle、签名或设备命令，不安装依赖、不拉取缺失对象；不把旧包、源码存在或组件测试当作已签名包、真机交互或迁移完成。

## 使用

Linux 上实测 Node.js 24.24.0、Git 2.56.1。运行目录为仓库根；测试只在临时目录创建合成文件，并读取已发布的 [0.1.3 源码清单](../../build-evidence/ide-preview-5edcdc0/source.sha256)。不需要联网或 Android 环境。

```sh
node --test rewrite/tests/preview-inputs/verify-inputs.test.mjs

node rewrite/tests/preview-inputs/verify-inputs.mjs candidate \
  --repo "$LOCAL_REPO" --source "$CLEAN_014" \
  --commit 11eac7c44c15273806a609ec3ec5b0b831b3bcef \
  --ui 9e9f6da684475dbebb7b221afb9b036cc2857c29 \
  --workspace b124a5e4edc4087cf4c309ad48b5c3b2664bdcaa \
  --version 0.1.4+5

# 对照演练，不是新包放行。输出为 control-rehearsal-only，预期退出 2。
node rewrite/tests/preview-inputs/verify-inputs.mjs control \
  --repo "$LOCAL_REPO" --source "$CLEAN_013"
```

- `LOCAL_REPO` 为本人信任的已有本地 Git 副本，须能读取对应完整提交及所检查树的元数据。对照提交是 5edcdc0e342a4a1d804b4ac64fcf599199ae45df。检查器只执行 Git 的 `cat-file -t` 和 `ls-tree -rz --full-tree`，不切换分支或修改索引。设置 `GIT_NO_LAZY_FETCH=1` 与 `--no-lazy-fetch`，禁止协议、替代对象、可选锁、提示、钩子和 fsmonitor。缺对象、命令不支持或超时均阻塞，不做联网回退。建议在独立禁网环境运行。
- `CLEAN_014` 或 `CLEAN_013` 须是已备妥的**独立源码目录**。只能包含 `flutter/tianxuan_flutter_ui`、`tablet_app`、`rust/agent-core`、`rust/android-bridge` 四棵产品树，保持 Git 的字节、文件名与可执行位。不要把包含 .git、源码清单、编译产物、local.properties、密钥或缓存的上层目录传给它。不要为通过检查而清理原检出。应使用不再被其他写者修改的副本，在 pub get、生成 JNI/AOT 及 Gradle 组包之前核对。
- 固定版本校验，不接收分支名、缩写、替代提交或相同版本号的其他内容。需要验下一版时，必须另审阅并更新冻结值和变更范围。

## 核对边界

1. 对照和候选各自固定完整 Git 提交、所选树的原始 NUL 记录摘要与逐文件 SHA-256 清单摘要。严格检查路径、对象类型、同名冲突、大小上限和文件模式，不跟随符号链接、不接受硬链接。按路径集合逐目录比对，遇到额外项不打开其内容。每个合法文件按 Git 的 blob 长度前缀和原始字节复算对象 ID，另按路径排序生成 `SHA-256␠␠相对路径 LF` 摘要。
2. 候选整个 UI 树必须与 UI 审阅一致，且相对 UI 包根的 57 项独立清单摘要匹配。应用 lib、test、diagnostics 与示例审阅内容双向比对。检查旧确认保护、示例计数接线及回归文件进入对应变更集，不能只复制某个入口或某个测试。对照 0.1.3，禁止 Android、Rust、锁文件和受保护配置变化；应用 pubspec.yaml 只能替换版本行。应用的顶层发布说明单独计，不等于产品变更。所有文件仍须符合冻结的候选总摘要。
3. 本次实测控制组 105 项、候选 113 项（UI 57、应用 44、agent-core 9、桥 3）。候选源码清单 SHA-256 为 `8ce2048493a38a57657e27500416b648c04ca91b47759b4a489f8db4f85cd48e`。UI 包清单使用 `./相对路径`，SHA-256 为 `3a6f262d3890f2e33b9dd104f990715ec6be4c16aba5366d4760efa46c8e86a6`。完整候选结果应与构建回执中的 `input-check.json` 逐字节一致。实际已填充的编译目录回放被拒绝。
4. 输入上限：Git 树记录 4 MiB、4,096 文件；单文件 16 MiB、总计 128 MiB。只支持此范围所需的 ASCII 路径字符、普通 Git blob 100644 或 100755。此检查不用于与恶意并发写入竞争，也不验证远程分支归属、评审人、签名或 Git 历史来源。信任锚是独立确认的提交、树及内容摘要。

输出单行 JSON。退出码 0 仅表示已锁定候选的输入一致；1 为阻塞，错误不输出私人路径；2 仅表示旧版对照成功。结果中的 `testsExecuted`、`apkBuilt`、`deviceVerified` 都为 false，代表检查器没有执行这些动作。组包、签名与真机另验。
