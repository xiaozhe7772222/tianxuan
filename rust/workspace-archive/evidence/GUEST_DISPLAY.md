# 合成路径：显示标签与共享存储提示是两次不同的判断

`guest_display` 只接收虚拟键和查询结果。**返回的 guest 文本不是登记、访问、所有权、可公开分享或需要挂载的证明。** 没有读写真实路径、没有查库，也不检查或启动 WebChat、终端、运行时、挂载或设备。这里的“共享”仅指旧版 Android 共享存储根的文字比较，不是公开发布或其他人的访问权。

## 源码与分工

[固定版本 v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 的 [Git blob 锁](contract.json)：

- WorkspaceManager.kt，`baf1abe5b45cf128c7129cf8973d58c9835b7173`。第 920–929、529–531 行是 linuxPathFor 及其边界判断；第 493–499、953 行是 usesSharedStorage 和共享根字面值。第 554 行将前者用于工程展示。第 472–484 行的会话工作目录入口有另外的查询和失败处理，此处没有实现。
- WorkspaceViewModel.kt 第 280 行还会单独检查共享存储访问状态。WorkspaceFileService.kt 第 165–177 行有相同的标签映射，但第 121–133 行另查登记、规范路径、根、可读性、取消关联与未完成导入等。TerminalWorkspace.kt 第 17–58 行有独立的工作区校验。两次字符串判断不能替代这些检查。
- WorkspaceManagerTest.kt 第 167、274、545 行分别体现同名、别名和嵌套工程；显示路径来自目录位置而非所选工程名。WebChat 端消费的已经是列表字段。本步不检查前端列表，不反推别名，不推断可读写项目。
- 在与 `9c233c6760969b08c6573b9f807a4ec1624a2a6b` 的 60 个 crate 文件逐一比对后另建副本。[列表投影](PROJECTION.md)已有的 canonical_shape 仅改为 crate 内可见，两处沿用同一种输入约束，不改变祖先过滤结果。

## 观察值、错误和语义

### linux_path_for：已有规范键到显示标签

1. 依次取目标 D、内部根 I、共享根 S 的规范观察。任何一项抛错都立即停止。即使目标明显在内部根下，旧代码仍先取得共享根，不能提前返回。此入口绝不接受原始登记字符串作为失败时的替代值。
2. 成功观察必须是合成绝对键，不含 NUL、空段、点段或双点段。非法的“成功”观察是输入不一致 InvalidObservation，不伪装成查询失败 CanonicalLookupThrew。键的形状不保证宿主已完成规范化或消除了链接。
3. 按“等于根，或以根加完整斜杠开头”比较，**先内部后共享**；两者重合时不会优先更长的根。恰好命中根时标签为 /workspace 或 /sdcard，不带末尾斜杠。旧版对根 / 追加分隔符会得到 //，保留这一字面边界。两个根均不命中时为 OutsideBothRoots，旧错误为“目录不在可关联空间内”。
4. GuestLabel 只保留所属显示空间和相对后缀。display_text 保留原层级、大小写、空格、反斜线、百分号与 Unicode 组合方式，不另做解码或整理。is_root 仅区分空间根，不将其当作工程。

### uses_shared_storage：原布尔提示与依据分开

| 输入 | 旧布尔值或错误 | 是否存在双规范键对照 |
|---|---|---|
| 名称逐字为 sdcard | true；不查登记和路径 | 否，ReservedName |
| 非保留名称，登记未找到 | false；不查路径 | 否，MissingRegistration |
| 查询登记抛错 | 传播错误，不等于未找到 | 否，RegistrationLookupThrew |
| 登记与共享根的规范观察均成功 | 判断目录键等于共享根，或以共享根加斜杠开头 | 是，CanonicalInsideShared 或 CanonicalOutsideShared。后者不代表一定属于私有根 |
| 登记路径规范化失败 | 仅此比较改用原登记字符串 | 否，Unresolved / StoredSpelling |
| 共享根规范化失败 | 仅此比较改用源码字面值 /storage/emulated/0 | 否，Unresolved / SharedRootSpelling |
| 两者均失败 | 两种回退组合后原样比较 | 否，Unresolved / BothSpellings |

`legacy_indicator` 保留旧布尔值；`observed_shared_membership` 仅当两个规范观察都有效时才有 Some 值。退回的原字符串即使看似位于共享根内，也可能有双点、空段等，不能作为真实归属，不从它构造 guest 标签。原版并未在这里做项目名称校验，/sdcard、SDCARD 和带空格的名称都不会触发保留名分支。两个入口独立，组件不互相代替查询。

## 合成差分

离线 Kotlin 2.3.20 / JRE 21 原样摘录 WorkspaceManager.kt 第 493–499、529–531、920–929 行，沿用第 953 行的常量。查询、上下文、目录与 DAO 由内存替身给出。仅在合成规范键间使用 Kotlin toRelativeString 做词法计算，不调用真实规范查询或访问存储。Node 独立检查源码锁、矩阵和完整轨迹；Rust 逐行比较显示标签、共享提示、错误顺序及未解析分类。

[guest-display.tsv](guest-display.tsv) 固定 LF 文件 SHA-256：`0de90973e2f2c039a3889bc46458b33f29e92eeea4ab3b323ce83265483466ac`。

- name、lookup、stored、directory、internal、shared：名称、登记查询（F 找到、M 缺失、! 抛错）、原登记字符串，以及目标、内部根和共享根的规范观察（! 为抛错）。两次判断使用同一组合成输入做并列比较，不表示实际先后调用共用缓存。
- mapTrace、guest、hintTrace、hint：Q 是登记查询，D、I、S 同上述，短横线表示未查询，感叹号后为错误位置或 outside。最后一列 0、1 分别为原版假、真。
- 16 个目标 × 5 个内部根 × 5 个共享根，另有 108 个名称及登记组合、72 个回退拼写组合、36 个特殊后缀和 16 个根重叠及边界案例。共 632 组、3,276 次虚拟查询。
- 显示：111 个内部标签、79 个共享标签、136 个根外、133 个目标查询失败、76 个内部根查询失败、97 个共享根查询失败。共享提示：170 真、432 假、30 次登记查询抛错。193 组用了至少一种文本回退，其中 40 组仍返回真。29 组在重合根下同时得到内部显示标签与共享命中，不能将一个判断改写成另一个。

```sh
node --check evidence/verify-guest-display.mjs
node evidence/verify-guest-display.mjs /path/to/tianxuan-v0.46.0
cargo test --locked --offline --test guest_display
cargo test --locked --offline --release --test guest_display
```

完整离线回归与 ARM64 库检查见 [crate 说明](../README.md)。
