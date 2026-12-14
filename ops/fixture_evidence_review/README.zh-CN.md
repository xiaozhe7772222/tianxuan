# 仅审阅：预览 0.1.3 的示例文档读写事件

本目录不是 APK 输入。它只在临时测试副本中包装**已经创建的那一个** `FixtureWorkspace`，用真实临时文件验证何时可以说“示例文档已打开”和“不同的文本已经替换原文”。没有改动应用入口、UI、权限、Rust ABI 或设备。事件不是授权，不证明普通应用身份、现有项目权限、Root、Shizuku、chroot、PRoot 或 PTY。

## 定位和接入边界

以下行号均固定于 `5edcdc0e342a4a1d804b4ac64fcf599199ae45df`（重写预览 `0.1.3+4`，不是上游 v0.46.0 源码行号）。`verify_inputs.mjs` 列出参与复现的 20 个 Git blob，包括两个包的源码、包描述、应用锁文件、分析配置及原测试。

| 文件与行号 | 实际行为 | 取舍 |
| --- | --- | --- |
| `tablet_app/lib/main.dart:20–23,48–57,70` | 先创建一份示例，再由 State 中的同一控制器持有 `widget.files`。 | 若今后接入，在创建成功后包装一次，保留同一实例供控制器使用；不可在 build 中新建示例或重复包装。停止观察与销毁控制器分开处理。当前入口未接线。 |
| `tablet_app/lib/fixture_workspace.dart:17–30,32–55,57–77` | 创建新临时目录及种子文件；检查项目、路径分段、链接与目录边界；列出目录。 | 不把初始化写入、路径检查、列目录当成文档读写。适配器不新增文件访问。 |
| 同文件 `79–106` | 第 86 行读取字节；前后检查 4 MiB 上限、读取期间版本是否相同，严格解码 UTF-8 并保留开头 BOM；第 102 行才返回文档。 | 只在外层 `await _fixture.open(...)` 成功返回后记录。不是“已在屏幕显示”或“编辑器已接收”。 |
| 同文件 `108–147,150–160` | 旧句柄携带所属实例、路径、原文、版本；检查文本、版本、同路径在途写。第 122、128 行两次内部打开作冲突检查，第 127 行写临时文件并 flush，第 131 行等待 rename，第 132–134 行更新版本并返回新句柄，最后清理。 | 包装原句柄的 `save`，不截取内部打开、不另读文件。只在外层保存正常返回且回传文本等于请求时区分同文和改文；返回的仍是同一包装器下的新句柄。不声称崩溃后持久化。 |
| `flutter/tianxuan_flutter_ui/lib/src/workspace.dart:147–179,204–240,243–275` | 控制器可以只列目录、复用缓存、无修改时直接返回 true；保存途中继续编辑，即使文件已替换也会返回 false。 | 不用选中标签、按钮动作或控制器布尔值推导 I/O。 |

## 三个字段与八个事件

`FixtureSignal` 只含 `binding`（本次包装对象的身份，`active` 仅指观察有效）、`attempt`（每个外层操作新建的对象，开始与完成用 `identical` 匹配，停止时为 null）、`kind`（下表）。不传路径、内容、句柄、异常、权限、时间或项目显示名。同名示例无法靠名字关联。这是进程内对象，不是线上身份凭证。

| kind | 含义及未来可用范围 |
| --- | --- |
| `openStarted` | 开始一次外层打开；不是成功。 |
| `documentOpened` | 本示例返回了文档；仅可作为同轮 `ReadEvent::FixtureDocumentOpened` 的候选。 |
| `openNotEstablished` | 打开未证实，保留原异常；不等于拒绝权限。 |
| `saveStarted` | 开始一次外层保存；不是成功。 |
| `changedTextCommitted` | 返回文本与请求相同且不同于原文。还须独立确认来自本轮用户编辑，才可作 `WriteEvent::UserEditCommitted` 的候选。 |
| `sameTextReplaced` | 同文替换仍会使旧版本失效，但不能算用户改文。 |
| `commitNotEstablished` | 异常或回传文本不符，不能说已提交，也不能保证已回滚。 |
| `observationStopped` | 仅一次终止通知。解绑后不再报告迟到结果，不取消文件操作、不代替撤权。 |

监听器在通知时同步开始，返回的 Future 不阻塞文件操作；同步抛错和异步失败均不改变原操作的返回或异常。监听器应短小且只消费事件，不重入文件操作。异步消费可能乱序，每次使用前都要核对当前实例、活动状态和该次操作，停止后丢弃待处理事件。

后续可信宿主还必须独立确定应用运行身份和权限上下文，将开始与完成对应到 **同一** `preview_report::Source` 的有效轮次，拒绝过期、重放、换项目和旧权限回调；未观察的另一维取 `Unobserved`，不得拿旧结果凑齐。开始新轮、超时、撤权、重启、切换或销毁时清空旧显示。此处不产生 `Route`、报告或 `preview_wire::Channel` 帧；没有可信宿主时能力面板应维持无报告状态。

## 离线复现

在含审阅目录和固定提交对象的本地仓库根目录执行。要求预先准备 Flutter 3.50.3、Dart 3.14.3、Node.js、依赖缓存以及支持符号链接的临时目录；不要使用真实项目目录作测试区。下例在单独目录中重建输入，不切换分支、不改工作树。为完全离线，请在仅允许回环通信的测试环境中执行；`--offline` 只限制 Pub 解析，不替代网络隔离。

```bash
set -euo pipefail
umask 077
kit="$PWD/ops/fixture_evidence_review"
rev=5edcdc0e342a4a1d804b4ac64fcf599199ae45df
review="$(mktemp -d)"
export GIT_NO_LAZY_FETCH=1
git ls-tree -r --name-only -z "$rev" -- \
  tablet_app/analysis_options.yaml tablet_app/pubspec.yaml tablet_app/pubspec.lock \
  tablet_app/lib tablet_app/test flutter/tianxuan_flutter_ui/pubspec.yaml \
  flutter/tianxuan_flutter_ui/lib |
  while IFS= read -r -d '' file; do
    mkdir -p "$review/$(dirname "$file")"
    git cat-file blob "$rev:$file" > "$review/$file"
  done
node "$kit/verify_inputs.mjs" "$review"
mkdir -p "$review/tablet_app/test/fixture_evidence_review" "$review/private-tmp"
cp "$kit/fixture_evidence.dart" "$kit/fixture_evidence_test.dart" \
  "$review/tablet_app/test/fixture_evidence_review/"
cd "$review/tablet_app"
export TMPDIR="$review/private-tmp" CI=true
export FLUTTER_SUPPRESS_ANALYTICS=true DART_SUPPRESS_ANALYTICS=true
dart pub get --offline --enforce-lockfile
dart format --set-exit-if-changed --output=none test/fixture_evidence_review
dart analyze --fatal-infos lib test
flutter --suppress-analytics --no-version-check test --no-pub --concurrency=1 --reporter expanded test
flutter --suppress-analytics --no-version-check test --no-pub --concurrency=1 --reporter expanded \
  --test-randomize-ordering-seed=341561 test/fixture_evidence_review/fixture_evidence_test.dart
node "$kit/verify_inputs.mjs" "$review"
```

输入核对只验证列明的本地文件：拒绝缺失、目录链或文件为符号链接、非普通文件、超过 512 KiB 或 blob 不符。不是签名、安全沙箱、并发篡改防护或 SDK 校验，也不检查未列出的文件。

Linux 主机隔离复测：测试前后固定输入均为 20/20，旧版本输入被拒；分析无问题；原 25 项加新 17 项全部通过，另按固定乱序通过 17/17。测试只在各自创建的临时目录使用真实读写、替换和局部 I/O 故障注入，覆盖缓存与未修改保存、BOM、项目/路径/链接/大小/解码/缺失错误、两次内部读取、替换前失败及重试、替换后异常、冲突、同文换版、并行操作、保存中继续编辑、A→B→A、同名实例隔离、读写中停止及监听器异常/迟到。未执行 Android 或设备测试。
