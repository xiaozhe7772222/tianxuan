# 已登记发行版 ID：借用只读句柄

[registered_reader](src/chroot_probe/registered_reader.rs) 是**只在 Linux 和 Android 编译**的 Rust 库入口，未接入预览、真实登记服务或设备。它只接受可信宿主预先选定且已打开的只读句柄、独立观察和单调时刻。不能通过路径、原始 FD 数字、脚本、旧回执或自报 ID 发起查询。只核对已登记来源中的单个 ID，不能推断应用授权、chroot 执行、PRoot、架构、目录内容、可写性或 PTY。

## 复用与边界

基线 `6374b2aca0274c03341e0c80bf1fcaa9979e8320`，runtime-core 树 `298ed52f12782ef79dcbac27162cf321fcfd3961`。从测试移入库，移除原测试专用适配器，集成测试直接调用正式入口。

- [原 probe](src/chroot_probe.rs) 已有 Unix 句柄检查和定位读，但独立 Report 不可交给[限时回执](GATED_RECEIPT.zh-CN.md)。两个入口共用私有 `object_id`、`revision` 和 `read_once`，整个库只有一处 `read_at`。原 probe 仍在 Unix 可用，保留自身的身份、前后版本与授权检查；新入口不调用 probe，不做第二次内容读。ID 解析、v1 编码、[目标保护](REGISTERED_TARGET.zh-CN.md)和 Gate 未改。
- 生产模块只借用目录和文件的 `&File`，接收宿主 `Frame` 并生成 Gate 的 `Snapshot`。不提供路径查找、另开文件、目录遍历、任意字段查询、写入、命令、授权申请、授权策略或系统设置。
- [夹具与测试](tests/registered_host_adapter.rs)只在 Cargo 为集成测试提供的 `CARGO_TARGET_TMPDIR` 下创建独占子目录，权限请求为 0700，重名跳过。固定自建的 guest、etc 或 usr/lib 和 os-release；不搜寻现有根目录或设备。仅夹具创建、写入、换名、制造内部链接和移除合成数据。退出时先比较测试目录与自己保留的目录句柄，类型或对象号不一致不删除；不清除整个 Cargo 临时目录。
- 测试过程假设临时父目录可信且没有不受控的并发写者。固定路径逐级检查和清理前的身份比较**不是**生产环境的原子防替换机制。文件系统对象和定位读是真实主机操作，登记、授权状态、观察序号、时刻及文件内容全是合成值。

## 一轮的检查点

| 顺序 | 输入和动作 | 失败处理 |
| --- | --- | --- |
| 绑定 | 显式登记、独立 Generation、只读 Handles、当前帧、排他截止时间 | 交原 Gate/Guard 校验，不能换同名来源或复用已消费的代。 |
| Begin | 新独立帧开始一轮，淘汰旧结果 | 不再取得后续帧或读取正文。 |
| BeforeRead | 用第二份独立观察再次核对同代、授权轮次、序号、时刻、持有对象、入口及文件版本 | 此处撤权、换轮次、入口替换或过期时内容读取次数为零。 |
| 定位读 | 只对已持有的文件调用一次 `read_at(buf, 0)`，长度来自已核版本且不超过 8192；不改变调用方游标 | 短读或失败为 Unreadable，不以有效前缀表示通过；未模拟内核短读。 |
| AfterRead 与交付 | 第三份帧和采集时刻、实际一次内容观察、单独的交付时刻，经原 Gate 接受 | 此时发生变化，即使读到预期 ID 也不能出示。 |
| current | 每次出示再交一份独立新帧，借用 v1 文本，不再读取正文 | 入口变化、撤权或已知失效立即拒绝。本同步适配器只保留第一次失效原因，再次调用不重取帧、不重复读取。 |
| stop | 宿主在重启、撤权、清理等变化时立即终止并清空显示 | 消耗 Reader，不能再调用它；所有权和关闭文件的责任仍属宿主。 |

## 每一帧

- `generation / serial / at_ms / selection / access` 来自可信宿主。时间在同一单调时钟域，序号严格递增。只有 Gate 经 Guard 核对本次登记、代、授权轮次、序号、对象、版本及时间后才读正文。适配器不发放权限。
- `current` 是独立的当前入口观察，含实际选择的 `source`（Etc 或 UsrLib）、目录及文件入口各自的元数据结果。不可从保留句柄复制，也不能把登记的来源当作当前观测。若来源、归属或范围不能确认，宿主必须传 None。无当前观察、来源与本帧授权不符、access 不是 RegisteredChrootRead 或本帧选择与授权不一致时，不取持有句柄的元数据。其他一致性与时序检查会使用本帧元数据，元数据采集本身不是授权判定。
- 无来源或来源矛盾时整对观察为 Unverified。现有 Guard 按顺序返回第一处未确认（RetainedRoot），不是证明目录已丢失。即使两处是同一 inode 的硬链接也不回退。元数据错误中 NotFound 或零链接数为 Missing，其他错误及零 inode 为 Unverified，未解析链接为 Indirect。目录、普通文件及其他对象分别归类。两端文件身份与长度、mtime 秒和纳秒、ctime 秒和纳秒均一致才保留版本。
- `refresh` 的 Ok 只表示已处理；`current` 的 Ok(None) 表示尚无回执，错误表示该实例失效，两种都应清空显示。只有新鲜复核后的 Ok(Some(...)) 提供借用的 v1 文本，且内容仍可能是 missing 或 denied。不要缓存副本。其他字段未测，保持未知，不填假值。

可信宿主仍须保证只读打开方式、已限定授权、当前命名空间、规范归属、串行观察、时钟可靠和失效时清屏。适配器不会监控未报告的变化，也不能认证宿主提供的事实。没有上述保证不能接入实际目录。测试没有进入 chroot，不代表应用具有设备权限。

## 离线复现

在此 crate 使用 Rust 1.85.1 和支持硬链接、符号链接的 Linux 主机，指定独立、可丢弃的 Cargo 构建目录。Android 仅交叉编译，不在设备运行。

```sh
export CARGO_TARGET_DIR="$(mktemp -d)"
cargo fmt --check
cargo test --locked --offline --test registered_host_adapter -- --test-threads=1
cargo test --locked --offline --release --test registered_host_adapter -- --test-threads=4
cargo test --locked --offline --doc registered_reader
cargo test --locked --offline --lib chroot_probe
cargo test --locked --offline --test gated_receipt --test registered_target
cargo clippy --locked --offline --test registered_host_adapter -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --offline --no-deps
cargo check --locked --offline --target aarch64-linux-android --test registered_host_adapter
cargo build --locked --offline --release --target aarch64-linux-android --lib
test -z "$(find "$CARGO_TARGET_DIR/tmp" -mindepth 1 -maxdepth 1 -name 'tx-metadata-*' -print -quit)"
```

首次移入库时，调试串行、发布四线程各 21/21（后续 Linux 宿主模型另加 12 项，见下）；终止后复用的编译拒绝 1/1；ID 解析 5/5，回执门 16/16，目标保护 17/17。格式、Clippy、文档、ARM64 测试类型检查与 release 库交叉构建通过，独占夹具目录零残留。计数器记录适配器的定位读尝试，不是内核系统调用跟踪。

原 14 项覆盖两种指定来源、游标不动、同名跨实例句柄、无当前入口、目录/文件改名后旧句柄仍存活、三个观察点与显示前替换、同 inode 改长度、撤权和换轮次、失效后不重复调用、缺失不回退、已删除仍持有的文件、最终与中间链接、缺 ID/歧义/错误 ID、8192/8193 字节及读前过期。新增 7 项分别覆盖未读无结果和消费式终止、同对象不同来源或未知来源、入口元数据错误、同文件独立版本冲突、完整元数据不能覆盖十种身份或授权错误、交付时钟倒退或过期、与旧 probe 的限定结果和游标对照。旧 probe 对 8193 字节返回 Oversized，新入口在绑定时已因 RevisionInvalid 截断。

## Linux 进程内的合成宿主模型

[测试宿主](tests/support/registered_owner.rs)只在 Linux 集成测试中编译，不改生产库、应用或 Android。基线 `7ecbf92dd16b01753c46e21c470e19410f601fe0`，runtime-core 树 `6b427fe451ed2d536ebcdb42227b21c36bd8ba44`。原测试帧直接指定了模拟授权和 epoch 1；Reader 负责核对，**不负责**创建用户选择、推动时钟或撤下已显示的文本。这里单独验证调用方的这些责任。只抽出原夹具的 `current_entries`，不复用会填入肯定授权的 `empty_frame`，也不重写 Reader、Gate 或 ID 解析。

**不提权边界**：这里的“同意”是测试里的一次合成选择，只对应当前夹具的发行版 ID。没有真实用户授权、系统权限检查、授权请求、权限变化或凭据。夹具先在私有 Cargo 临时目录准备文件和只读句柄，宿主只在明确选择后拿这些句柄送给 Reader。没有任意路径输入、目录搜索、真实系统镜像、设备、命令、chroot 执行、后台计时或界面。生成登记与准备夹具本身不代表已同意读 ID。

| 输入或状态 | 只在本模型内发生的行为 |
| --- | --- |
| Unasked / Awaiting / Declined / Withdrawn | 未选、待回答、拒绝、撤回均无可用 Reader，刷新和出示不发帧、不读正文。 |
| Question、Answer | 每次询问换独立的进程内身份。只消费本实例当前询问的回答；拒绝不绑定。过期、被替代、跨实例或 A→B→A 前的回答无效，也不能破坏当前有效显示。 |
| AllowIdUntil、epoch、Generation | 仅明确的 AllowFixtureId 触发绑定。每次非终止状态切换都清屏、终止旧 Reader、递增 epoch 并更新 Generation；重新同意也不恢复旧回执。 |
| tick、截止时间 | 测试显式推进单调毫秒，允许相同值；从提出选择起的 20 毫秒仅是合成窗口，不是产品策略。回答、刷新、出示都不延长窗口。到达截止点即撤下等待或显示，不用等下一次读取。 |
| serial、Batch | 绑定和出示各预留一个序号，刷新一次预留三个，检查加法无溢出。各阶段独立取得当前入口，未用的序号不再复用。串行模拟调用内时刻和选择不变。 |
| refresh、display、visible | 刷新先清屏。只有 Reader.current 的新鲜借用文本可交给同步渲染回调；模型不缓存文本。可出示也可能是 denied，不说明读成功或用户撤回。 |
| replace、Invalidated、Expired | 切换夹具先撤下旧状态，要求新选择。刷新或显示时发现同名目标已替换，旧绑定立即作废；再次明确同意也不能覆盖旧句柄与新入口的错配。 |
| Terminal | 时钟回退、截止时间加法溢出、epoch 或序号耗尽会清屏并终止该实例，不能回绕，也不开始半次刷新。 |

该模型只验证单进程串行事件。测试主动驱动 tick，不能证明真实宿主会按时唤醒、跨线程原子地撤权、保护命名空间或阻止外部复制文本。生产接入仍要由可信宿主独立保证这些条件，不能将该测试模型作为系统授权实现。

### 仅主机复现

在此 crate 的 Linux 测试主机用 Rust 1.85.1 运行。第一组仅 12 项模型测试，后两组各含原 21 项与这 12 项，不把重复运行相加。

```sh
export CARGO_TARGET_DIR="$(mktemp -d)"
cargo fmt --check
cargo test --locked --offline --test registered_host_adapter owner:: -- --test-threads=1
cargo test --locked --offline --test registered_host_adapter -- --test-threads=4
cargo test --locked --offline --release --test registered_host_adapter -- --test-threads=4
cargo clippy --locked --offline --test registered_host_adapter -- -D warnings
test -z "$(find "$CARGO_TARGET_DIR/tmp" -mindepth 1 -maxdepth 1 -name 'tx-metadata-*' -print -quit)"
```

模型 12/12，完整集成调试和发布各 33/33。格式、Clippy 与夹具零残留检查通过。此步未构建或运行任何 Android 目标。
