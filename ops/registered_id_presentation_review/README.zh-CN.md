# 已登记发行版 ID：五种局部展示状态

**“发行版标识与当前登记一致”不能改写成“chroot 可用”。** 这是只读 ID 核对的一条独立说明。既不填入 Flutter 的 RuntimeEvidence，也不令已有运行报告过期、改变首选权限或推断检查结果。本次没有接通宿主、文件读取入口、Flutter 应用、Android 或设备。

## 两侧输入

- Rust 基线 `142e424f160cfb355584786310e62f5c4539e602`，runtime-core 树 `d78a87c5d2f3ae8b07dd35d368e366647ec9d5df`。原 [Gate](../../rust/runtime-core/src/chroot_probe/gated_receipt.rs) 只返回完整回执或错误。[既有对照](../RUNTIME_PROJECTION.zh-CN.md)是静态字段审计，不是展示转换器。新接口只使用原有的同轮验证结果和原展示复核；不修改借用句柄的 Reader、授权或数据输入。
- Flutter 对照 `46e338dd21976bee1b270bd7c69d202c9e6a2440`，`flutter/tianxuan_flutter_ui` 树 `e34bcddd820cd95681056b578993ee51f8bdd89e`。核对 `lib/src/runtime_capabilities.dart`（blob `e252dafd7e9437bd69ac2a300a635ec798b92763`）、`lib/src/runtime_status.dart`（`2c6f92f6f65ddff47bbc702da0bdaaf5b07e332e`）、`lib/src/ide_shell.dart`（`4e5d4518e5984c3e2ca5b07f8f5c664c20b14a67`）。RuntimeEvidence 确认后端需要明确的名称及对应能力通过；顶栏依次处理过期、检测中、降级、已确认后端和无结论。工作区按控制器实例绑定。七项能力中没有登记元数据这项。

## 合同

`Gate::presentation(now, now_ms)` 返回借用的 IdPresentation，提供 `scope()`、`state()` 和固定 `code()`。scope 固定为 `read_registered_os_release_id`。它与原 `current` 共用复核，每次调用都需要新的观察序号；不能为了同时取两种结果重复提交同一帧。旧回执文本、显示码、外部 JSON 和手工 Report 均不是展示接口的输入。

| state / code | 单独展示的文字 | 依据 |
| --- | --- | --- |
| Unknown / unknown | 发行版标识：尚未确认 | 没有结果、刷新中、缺失或拒绝的内容回执、无选择、撤权以外的授权异常、来源不明、时钟回退、旧帧或其他未确认情形。 |
| Expired / expired | 发行版标识：核对已过期 | 排他截止时间已到或明确的 Expired 终止。不是整个运行报告过期。 |
| Revoked / revoked | 发行版标识：本项读取许可已撤回 | 仅明确的 Revoked，不把 Denied、换轮次或一般权限变化解释成撤回。 |
| WrongSelection / wrong_selection | 发行版标识：当前目标与登记不符 | 当前选择不匹配、明确目标替换、选中目录或文件变成另一个同类型对象。单独的旧持有对象错配、未知入口或文件里 ID 不符不证明用户选错。 |
| Matched / matched | 发行版标识：与当前登记一致 | 仅本轮已接受的完整字节经原 ID 校验生成 Supported，且出示时同代、轮次、序号、目标、版本和时间复核仍通过。 |

状态不含登记名、对象号、文件正文、权限或后端。保留原 Gate 的首次终止原因，不把旧实例的原因套用到新实例。开始刷新、切换或停止必须撤下旧值并按需换代；复制的状态不具有时效或权限。此接口不能证明观察来源真实、自动驱动时钟或清理外部缓存。

## 跨语言验证

[Rust 合成测试](../../rust/runtime-core/tests/support/id_presentation.rs)用五次独立的门控决定逐字节核对[五行 NDJSON](../../rust/runtime-core/tests/fixtures/registered-id-presentation.ndjson)，SHA-256 `5cef38a7266741847017dc1780ff2e6308eed736a54ffde8d7060fe4673bbc32`。每行只有 scope 和 state，LF 分隔。[隔离 Dart 测试](registered_id_badge_test.dart)用穷举常量独立生成同一份字节，不把文件解码成可信报告。它把合成说明放在真实 IdeShell 外侧，不改现有部件和发布代码。

七种独立运行报告：无报告、仅报名称、单项检测中、权限降级且项目读写不同、确认 PRoot、独立确认 chroot、整体过期。每种八次切换，让四种非匹配状态都紧跟一次匹配。逐次检查旧文字已消失、局部和顶栏读屏文字、顶栏标题、首选与生效权限、后端、七项能力及无额外刷新入口；报告源无写入通知，内存工作区无文件打开或保存。这里只验证并列展示和合同一致性，不是端到端桥接、真实应用授权或读屏设备验收。

## 离线复现

从包含本改动的仓库根目录执行。需 Rust 1.85.1、可本地读取的上述 Flutter 提交、Flutter 3.50.3 / Dart 3.14.3 和本地包缓存。只在独立副本运行。此处生成的 Flutter 锁文件 SHA-256 是 `9af1eba6fad60a1a3b9c205f2d627ca388342b06ae0e107811776892a39dc720`。

```sh
set -eu
work="$(mktemp -d)"
export CARGO_TARGET_DIR="$work/target"
(
cd rust/runtime-core
cargo fmt --check
cargo test --locked --offline --test gated_receipt presentation::
cargo test --locked --offline --test gated_receipt --test registered_target
cargo test --locked --offline --release --test gated_receipt
cargo test --locked --offline --doc gated_receipt
cargo clippy --locked --offline --test gated_receipt -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --offline --no-deps
)
rev=46e338dd21976bee1b270bd7c69d202c9e6a2440
test "$(git rev-parse "$rev:flutter/tianxuan_flutter_ui")" = e34bcddd820cd95681056b578993ee51f8bdd89e
mkdir -p "$work/ui/test/fixtures"
git archive "$rev:flutter/tianxuan_flutter_ui" | tar -xf - -C "$work/ui"
cp ops/registered_id_presentation_review/registered_id_badge_test.dart "$work/ui/test/"
cp rust/runtime-core/tests/fixtures/registered-id-presentation.ndjson "$work/ui/test/fixtures/"
cd "$work/ui"
dart pub get --offline
dart format --output=none --set-exit-if-changed test/registered_id_badge_test.dart
dart analyze --fatal-infos test/registered_id_badge_test.dart
flutter --no-version-check test --no-pub --concurrency=1 -r expanded test/registered_id_badge_test.dart test/runtime_status_test.dart test/runtime_capabilities_test.dart
```

新增 Rust 9/9，含原用例的回执测试调试与发布各 25/25，目标检查 17/17，编译拒绝 4/4。Rust 格式、文档、Clippy 和 Dart 格式、分析通过。Flutter 新增 8/8，含原两组共 28/28。重复运行不累计为新用例。
