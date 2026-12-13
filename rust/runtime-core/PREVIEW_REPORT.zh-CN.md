# 普通应用预览：当前实例的只读运行报告

`preview_report` 只回答一个问题：**若可信宿主确认本轮在普通应用路径内运行，并报告当前隔离示例已发生的文件操作，UI-8 可以如实显示什么？** 没有这一确认时不产生报告。当前预览没有接入本模块；以下四种样式全是合成数据，不是设备结果。

[静态投影审计](../../ops/RUNTIME_PROJECTION.zh-CN.md) 已说明，登记镜像、具名读取、直接设备基线都不能替代应用报告。这里补的是宿主**发出快照之前**的实例隔离、轮次去重和失效逻辑，不复写 Flutter 的显示规则。没有路径、文件内容、设备号、权限票据、通用命令、回调或外部数据解析入口；不读取设备、探测权限、开启后端、启动进程、读写工作区或调用 FFI。

## 源码依据与刻意保留的区别

原版：[v0.46.0 / 4fd6a50](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024)。以下按模块和文件名定位，完整 Git blob 标识对应核读版本。

| 文件及行号 | Git blob | 与这里的联系 |
| --- | --- | --- |
| app/TianXuanApplication.kt:80–104 | 1479fae2f43d75655e587e71be7e996657352147 | 应用启动时单独执行权限恢复，隔离进程不走这条初始化链。启动本身不是权限已确认。 |
| runtime/privilege/PrivilegeManager.kt:27–134、521–578、688–696 | ef580636e89164163d75f5003a14180769c6b275 | 冷启动分开首选、生效与检查状态；复查发现失效时更新生效值。旧版可降级为 PRoot；此处只清除报告，不据此推断任何 Linux 引擎。 |
| feature/home/HomeViewModel.kt:127–154 | 1447321552bc3f9d2f04b7bba85ab83403b2f5db | 首页消费共享状态，手动复核是另一入口。该模型不实现复核本身。 |
| feature/chat/ChatViewModel.kt:142–148 | 944791e7beac6dab1f6af16c3f848d132c2f58f7 | 先核验，再跟踪变化和撤权，不沿用旧肯定结果。 |

新边界依据：[预览源码 6bc166c](https://github.com/xiaozhe7772222/tianxuan/tree/6bc166c24bd74906e4a46a766691478367f88990/tablet_app) 和 [Flutter UI-8 / 0503acf](https://github.com/xiaozhe7772222/tianxuan/tree/0503acfcf0ab01ec559710c85a595a7b15423143/flutter/tianxuan_flutter_ui)。以下仅针对这些快照。

| 文件及行号 | Git blob | 不能混用的结果 |
| --- | --- | --- |
| tablet_app/lib/main.dart:7–31、48–78 | 5eb09191e0c8e4f7be58bcce76f3e98ff0404e8c | 建示例、显示原生策略提示、创建控制器；此版 IdeShell 没有注入 runtime。 |
| tablet_app/lib/task_bridge.dart:4–35 | 17ff45ebfab0954b17cb44b6894ae8b1e7417dc6 | 只检查策略 ABI 和指定任务状态转移，不提供普通应用权限、文件权限或后端证明。 |
| tablet_app/lib/fixture_workspace.dart:6–27、29–52、54–89、91–138 | 5a63a2627cfaab5c6e4a68a1ae8374d157bac11b | 每次创建是新的示例，名字相同不共享身份。目录列表、实际打开和用户编辑提交分别判断。 |
| tablet_app/test/fixture_workspace_regression_test.dart:164–202、264–305 | 777f5bf7395da66031cf3cf05b408ec8204125c5 | 提交失败不能标成功；同名同路径的新旧示例互不继承。 |
| tablet_app/FIXTURE_WORKSPACE_REGRESSION.zh-CN.md:38–43 | 5e2402e2eb8ea19be769c933207907f8ca4dd3f5 | 该版另有开头 BOM 与内容 A→B→A 的诊断缺口。一次已发生的写入不等于无损往返、版本隔离或掉电持久性。 |
| UI-8 lib/src/workspace.dart:105–114、147–179、204–275 | 7bf7f3cb41f871c90d554a1fb81df6d9a08680c0 | open 可能仅选中缓存；save 在无改动时可直接返回 true，提交期间又编辑则可能返回 false。不能直接取控制器布尔值。 |
| UI-8 lib/src/runtime_capabilities.dart:3–136；runtime_status.dart:3–89 | e252dafd7e9437bd69ac2a300a635ec798b92763；2c6f92f6f65ddff47bbc702da0bdaaf5b07e332e | 显示类型和监听解耦；显示数据不带应用身份、顺序号或授权代次，不能由 UI 对旧回包补做身份验证。 |

## 只观察已发生的事件

每轮仅接受**同一应用运行实例、同一示例实例和同一授权周期**的两项独立事实。没有某一项时传 Unobserved，不从其他轮次拼接。不能为了填面板自动打开、试写或执行任何操作。

| 输入 | 在这条路径的含义 | 可产生的面板结果 |
| --- | --- | --- |
| Route::Unconfirmed | 本轮未独立确认普通应用路径，哪怕有打开和提交事件 | 无报告 |
| Route::ConfirmedOrdinaryApplication | 可信宿主确认当前作用域正在直接使用普通应用路径 | 可以显示生效权限为普通应用；不是对其他权限的否定判断 |
| ReadEvent::Unobserved | 无本轮文件读证据 | projectRead 未检测 |
| DirectoryListed | 仅取到目录列表，未证明打开项目文档 | 未检测 |
| CachedBuffer | 选中内存中已存在的缓冲区 | 未检测 |
| OpenNotEstablished | 打开未成功或结果无法归属于此轮有效文档 | 未检测，不推断拒绝 |
| FixtureDocumentOpened | 当前示例文档实际读取、解码成功，宿主确认属于本轮 | projectRead 通过，仅此示例 |
| WriteEvent::Unobserved | 无本轮提交证据 | projectWrite 未检测 |
| FixtureSeeded | 启动时写入初始示例 | 未检测 |
| UnchangedBuffer | 编辑器未改动，没有提交 | 未检测 |
| CommitNotEstablished | 仅暂存、版本冲突、替换失败或无法确认提交 | 未检测，不推断拒绝 |
| UserEditCommitted | 当前示例内的用户编辑已真实提交；在上述预览源码中要求成功完成最终替换，不是只写暂存文件 | projectWrite 通过，仅此示例 |

以上只记录**已发生的成功事实**；失败原因属于原操作的独立错误呈现，不标成一般能力诊断。保存中的内部版本复核也不自动产生另一次用户文档打开。若宿主有独立的权限拒绝或检测失败结果，应另行核验并交由对应的更完整报告源处理。

## 报告的七个输入

`Report::ui8_json()` 仅用于比对字段，**不是 Flutter 已支持的接入协议，也不是可重放的证明**。不接收 JSON 作为输入。合成夹具按没有成功文件事件、仅打开、仅提交、两者皆有的顺序，给出[四种样式](tests/fixtures/preview-ordinary-ui8.ndjson)。

| UI-8 输入 | 本模块可给的值 |
| --- | --- |
| preferredPrivilege | null，未读取偏好 |
| effectivePrivilege | application，仅在当前普通应用路径获确认时 |
| privilegeStatus | active，仅表示该普通应用路径正在使用 |
| reportedBackend | null，没有选择或探测任何 Linux 后端 |
| observedAt | null，宿主提供的是单调计时而非 UTC 时间 |
| expired | 当前可借用报告仅为 false。到期不再返回报告，宿主应清空显示 |
| checks | root、shizuku、chroot、proot、pty 始终 notChecked；projectRead、projectWrite 各自只能是 notChecked 或 passed |

## 轮次、截止与失效

1. 每个绑定单独创建一个 `Source::default()`。初始为空，不从旧项目名、旧启动、已保存 JSON 或外部入口恢复。宿主必须正确认证并隔离实际对象；模型不验证 Android UID 或项目路径。
2. `begin(now_ms, until_ms)` 只创建一次性观测标识，不发起操作。用同一可信单调时间域的毫秒数；截止值由宿主明确给定，不猜测有效期。新轮次立即废弃老报告和待到达结果；无效窗口同样清空并拒绝。
3. 真实事件的所有者保管该轮标识。用 `Round::observed` 消耗它，延迟回调携带这个 `Observation`，不是裸布尔值。每轮使用独立、不可从数值或文本构造的对象身份。两个相同名字、相同时间、相同内容的示例不能交换结果。
4. `publish` 在检查时钟前先核对本轮身份。旧轮、其他项目或此前启动的回包不会影响新报告、待回轮次或时钟。只有当前轮、未到期、普通应用路径已单独确认才发布。该检查不是授予文件或系统访问权限。
5. `current(now_ms)` 每次显示前重查截止值。到期或未确认时不返回报告，不能复用上一次的肯定值。时间倒退会关闭来源。应用重启、切换项目、授权变化、撤权、释放时，调用 `retire` 作终止性清除，重新绑定需新来源。重复关闭保留首个原因。
6. 无内部定时器或消息推送。宿主负责在变化或截止时主动移除已显示的快照、按序发布并拒绝延迟传输，不跨绑定保存序列化结果。Rust 借用规则阻止在同一对象失效后继续使用旧报告引用，不能撤回已经复制到外部的字符串。若宿主虚报身份、时钟或事件，模型不能自行发现。

| 拒绝 | 结果 |
| --- | --- |
| InvalidWindow | 截止值小于或等于开始时间，不保留上一轮 |
| StaleRound | 不是当前待完成轮次，不影响当前来源 |
| Expired | 发布时已到截止值；若展示检查已清除该轮，再到的回包为 StaleRound |
| UnconfirmedRoute | 当前普通应用路径未确认，清空此轮 |
| Retired | 终止状态，不可用同一来源恢复。原因分 Restarted、ProjectChanged、AuthorityChanged、Revoked、Disposed、ClockRegressed |

## 复验

从 crate 目录执行，Rust 1.85.1。12 项新增测试含 50 种路径和读写组合、六个回包的 720 种顺序、同名不同实例、重启、撤权、截止边界、旧回包与时钟倒退。另有两项预期编译失败的文档测试，检查一次性轮次和报告借用约束。主机全库 debug、release 各 98 项，另计文档测试。ARM64 只交叉编译并检查目标文件，未上设备。

```sh
cargo fmt --check
cargo test --locked --offline --test preview_report
cargo test --locked --offline --all-targets
cargo test --locked --offline --doc
cargo test --locked --offline --release
cargo clippy --locked --offline --all-targets -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --locked --offline --no-deps
cargo check --locked --offline --target aarch64-linux-android --tests
cargo build --locked --offline --release --target aarch64-linux-android
out=${CARGO_TARGET_DIR:-target}
rustc --test --emit=obj --crate-name tianxuan_preview_report_synthetic --edition 2021 --target aarch64-linux-android --extern tianxuan_runtime_core="$out/aarch64-linux-android/release/libtianxuan_runtime_core.rlib" tests/preview_report.rs -o "$out/preview-report-aarch64-tests.o"
readelf -h "$out/preview-report-aarch64-tests.o"
nm --demangle "$out/preview-report-aarch64-tests.o"
```

本次另用 Node 解析四条夹具，按 [#13 核验器](../../ops/verify_runtime_projection.mjs) 固定的 UI-8 输入、枚举与七个能力键逐一比对。测试没有接入 Flutter 或实际预览；当前预览不得因此显示为已经取得任何应用内报告。
