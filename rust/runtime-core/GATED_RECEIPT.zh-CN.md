# 已登记发行版标识：限时回执

`chroot_probe::gated_receipt` 连接两个原先独立的检查：**本次提供的字节里有唯一、匹配登记的发行版 ID**，并且**同一登记、授权轮次、目录和文件的持有对象与当前入口，在各次独立观察中仍相符**。仅当两项成立且没过期，才可取出 v1 的 `supported` 回执。回执只描述这一项元数据，不能据此推断应用权限、真正进入 chroot、后端就绪、可写或可启动终端。

这是纯 Rust 数据处理。模块不读取路径或文件、不运行探针、不索取权限，也不接 Android、Flutter 或 APK。本次只有合成观察。真实接入前仍须由可信宿主保证信息来源、已限定授权、数据和对象归属、原子性及时间有效性。

## 避免重复

依据 `d3c955f8d470b4be104cf2052dd8bd802eb3d8c3`，runtime-core 树 `41469edbb6dd87e1ff10a8e186bb092dfbd0ccfe`。上游 v0.46.0 开发者健康检查的源码对应见[登记元数据](REGISTERED_CHROOT_READ.zh-CN.md)和[目标替换保护](REGISTERED_TARGET.zh-CN.md)，本次是新增组合，不改旧检查流程。

| 原模块 | 已有范围及本次处理 |
| --- | --- |
| `src/chroot_probe.rs:153–192,194–308` | 复用私有纯函数 `verify_release`，仅移除其 Unix / 测试编译限制并声明子模块。不调用 `probe` 或打开句柄；原 Unix 适配保持原条件。 |
| `src/chroot_probe/receipt.rs:5–85` | 复用 v1 的字段、原因、640 字节上限和 64 位对象号字符串，不新增成功类型。独立 JSON 本身没有当前性。 |
| `src/registered_target.rs:217–302` | 原样复用 `Guard`、一次性代、严格序号、对象和版本比较、回调身份与终止原因。此层原本不解析 ID、不生成回执。 |
| `src/read_only_request.rs` | 仅比较非交互请求与观测；不参与元数据回执。 |
| `src/preview_report.rs`、`src/preview_wire.rs` | 属于普通应用临时示例，不接收本回执，不把结果提升为项目权限。 |

## 宿主输入与使用顺序

1. `Gate::bind(registration, generation, baseline, now_ms, until_ms)`：独立预期登记和代，与当前可信基线比较。沿用 [Snapshot 全字段契约](REGISTERED_TARGET.zh-CN.md)，包含两个对象各自的持有与入口身份。单调毫秒必须来自同一时钟域，`now_ms < until_ms`；边界排除等号，不能续期。同代的匹配绑定尝试即使时间无效也已用掉。
2. `begin(before, now_ms)`：立即淘汰上一份缓存；调用方同时清空旧显示。独立新观察通过才交出不可复制的 Request。它不是读取授权或操作指令。
3. `Request::observed(after, observed_ms, read)`：消费本轮请求，把观察后的独立快照、采集时间、`Read::Bytes` 的完整借用字节或 `Read::Unreadable` 绑定为一次性 Response。未获得完整数据时不能传前缀。取消时丢弃请求或响应，不能把旧字节挂到新一轮。
4. `accept(response, delivered_ms)`：先检查本实例及本轮、采集后对象和版本，再核对采集及交付时间。要求上次有效时间 ≤ 采集时间 ≤ 交付时间 < 截止时间。至多解析 8192 字节，要求长度与已验证版本一致；解析后不保留原文。返回 Ok 仅代表已处理，不等于内容通过。
5. `current(now, now_ms)`：每次出示都要再交一份新观察，重验同轮、对象、版本、授权和时间。只有此入口返回借用的 v1 JSON；None 表示应清空，并非拒绝权限。不得留存副本、倒灌旧 JSON，或凭 `verifiedBackend` 认定活跃执行后端。
6. `observe` 和 `stop`：即使没有请求或收到的是过期轮次，也须独立通知当前宿主变化。新快照序号严格递增，时间可相等但不可倒退。过期、时钟回退或本次目标失效会清空缓存并永久关闭该实例，保留首个原因。不同实例或被替代的 Response 返回 `StaleRound`，不影响当前缓存、序号或时钟。错代观察若附在**本轮**请求上，则当前实例失效。

没有后台计时或自动撤销显示。宿主须在截止点及撤权、重启、清理、换代、销毁等事件时主动清空。状态机无法辨认伪造的来源、重标序号的旧数据、未报告的中间替换，也不能验证字节确实来自该对象。不得将不受信的表单、脚本或外部回执直接用作宿主数据。原有独立 v1 编码器仍可单独使用，不能代替这条完整路径。

## v1 的 17 种情况逐项分流

下面是本门控内的行为，不修改 v1 原始含义。跨实例旧回包、过期、时钟回退另走上述错误路径，均不合成成功或复用旧值。

| v1 情况 | 目标仍有效时的内容回执，或提前截断的代表性检查 |
| --- | --- |
| supported | 唯一有效 ID 与登记完全相符，长度和版本一致，出示前再核验。 |
| missing / registration | 缺选择：`NoSelection`，不返回回执。 |
| missing / directory_handle | 已持有目录缺失：`RetainedRoot / Missing`，不返回回执。 |
| missing / release_handle | 已持有文件缺失：`RetainedRelease / Missing`，不返回回执。 |
| missing / release_id | 已有完整字节但没有 ID，返回该 missing 回执。 |
| denied / not_authorized | Checking、Denied 或 Revoked，目标失效。 |
| denied / wrong_backend | OtherBackend，目标失效。 |
| denied / different_registration | DifferentSelection 或 DifferentGrant，目标失效。 |
| denied / authorization_changed | EpochChanged 或明确终止，目标失效。 |
| denied / wrong_directory | 目录持有对象或当前入口不一致，目标失效。 |
| denied / wrong_release_file | 文件持有对象或当前入口不一致，目标失效。 |
| denied / metadata_unavailable | RevisionMissing 或对象未确认，目标失效。 |
| denied / oversized | 快照合法但提供的字节超过上限，返回该 denied 回执；若快照本身已超限则更早被 RevisionInvalid 截断。 |
| denied / unreadable | 明确不可读或限内长度不符，返回该 denied 回执。 |
| denied / changed_during_read | 版本或对象已改变，目标失效。 |
| denied / malformed_release | 无效 UTF-8、NUL、歧义 ID 等，返回该 denied 回执。 |
| denied / unexpected_release_id | ID 合法但不等于已登记的来宾 ID，返回该 denied 回执。 |

## 验证

在此 crate 以 Rust 1.85.1 离线运行。仅执行两组合成测试和限定的编译拒绝测试，未运行原系统或文件探针。Clippy 编译其他目标但不运行它们。

```sh
cargo fmt --check
cargo test --locked --offline --test gated_receipt
cargo test --locked --offline --release --test gated_receipt
cargo test --locked --offline --doc gated_receipt
cargo test --locked --offline --test registered_target
cargo clippy --locked --offline --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --offline --no-deps
cargo check --locked --offline --target aarch64-linux-android --test gated_receipt
cargo build --locked --offline --release --target aarch64-linux-android --lib
```

组合测试主机 debug 和 release 各 16/16，目标保护回归 17/17，编译拒绝 3/3（重复消费响应、将旧 Report 作为响应、终止后沿用借用文本）。组合测试逐个对照原 `examples/chroot_read_receipts.rs` 的 17 种合成结果：6 种可在目标有效时编码，11 类对应的身份或权限问题在门控层直接截断。还覆盖同名跨实例、迟到成功覆盖新失败、A→B→A、四个对象位置替换、采集与交付时间倒置、取消和过期。ARM64 只做测试类型检查与库交叉构建，不表示设备通过。
