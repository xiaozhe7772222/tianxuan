# observeProjects：一批已给定的登记，按原顺序投影

`observe::observe_batch` 只处理一次已经给定的列表和逐项合成观察。它不是 `listProjects()` 的实现，不发现目录、登记数据、订阅 Flow、缓存前一批或排序。屏幕上出现或消失一行均不改变登记与所有权，也不构成访问、启动、恢复、删除或挂载的许可。

## 证据与范围

起点为 [v0.46.0](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024) 的[已锁定源码](contract.json)。独立副本以提交 `ec584107f494a2ba4ae6d82f7369b7e8fb9658d2` 的 75 个 crate 文件逐项校验，保留原有[祖先过滤](PROJECTION.md)和[单行七字段](PROJECT.md)实现与测试。

| 文件与 Git blob | 依据 |
|---|---|
| WorkspaceEntity.kt，`4767fe96a6a1f4f50f027061cef482a6e6b1e8a7` | 12–19、23–24 行。name 为主键，path 不是唯一键。原查询按 createdAt 升序，没有规定同一时间的次序。 |
| PersistenceRepositories.kt，`fdad250f3443d59d46b2cb8b7580da1f9f0bc5a1` | 35–41、215–220 行。RoomWorkspaceRepository 将 observeAll 交给 DAO。 |
| WorkspaceManager.kt，`baf1abe5b45cf128c7129cf8973d58c9835b7173` | 150–152 行是本次投影；184–196 行完成过滤；546–560 行是逐行转换。154–172 行是**另一条**路径，涉及发现、再次检查、写入和按名称小写排序，不能混用。 |
| WorkspaceViewModel.kt，`7fb56df6f3e8a4cafd38351258e00b75139e0862` | 226–230 行消费 observeProjects。加载状态、订阅策略和名称列表仅作调用点证据，不在本实现内。 |

差分参照原样提取第 151 行表达式、184–196 行函数与单行转换体。合成 File 只按预设返回观察或抛出指定异常。为逐项记录结果，把原单行函数改名，在同签名包裹函数中记录阶段、返回值与异常后原样返回或重新抛出；不提前给定一行是否显示。类型、包名、guest 路径与大小仍运行[上一步的参照](PROJECT.md)，大小阶段使用标准库 FileTreeWalk 和虚拟 File，两个静态链接检查绑定到合成观察；已检查编译字节码。没有运行 Room、真实协程、文件访问或设备。

离线 JRE 21 与 Kotlin 编译器、标准库 **2.3.20**，标准库 SHA-256 见 [SIZE.md](SIZE.md)。项目声明的是 **2.4.21**。这不是该版本、Android 或异步取消行为的实测。Node 复验无需额外编译器。

## 两层失败语义

1. 输入每行给出 Entity 四列、Initial 外层检查和后续独立 Snapshot。按整批原顺序先查询 isDirectory；某行抛错在逐行 runCatching **之外**，整批返回 BatchError::DirectoryThrew 和下标，不产生部分列表。返回 false 只过滤当前行。
2. 对仍存在的行先集中收集规范键，再独立观察一次，用完整段前缀筛掉祖先。规范查询抛错只影响本次查询：第一次失败不加入集合，第二次失败保留该行。集合去重的是比较用的键，**不是输出行**。相同路径、同一规范键的不同名字及同时间行都不重新排序或合并。
3. 仅对留下的行按序调用 project_from_entity。转换中再次检查目录；此时抛错是 Suppressed，返回非目录是 ReturnedNull。列表 null、暂存名称也分别保留空值原因。类型、guest 或大小的未捕获异常丢弃这一行，继续下一行；包名助手内部已吞掉的异常仍可显示空标签。一个子项哪怕随后为空或抛错，也不会让先前已过滤的父项重新出现。
4. 成功时 decisions() 按输入下标保留 Visibility 及 Filtered、ReturnedNull、Suppressed 或 Displayed；displayed() 只含与旧版 mapNotNull 同序的成功项，保留原行号、七字段和独立诊断。原行号只在当前批次有效。新旧批次之间不继承任何信息。
5. 无效合成观察不能伪装成可吞掉的旧版异常。实际到达的错误规范键、非法直接子项名、坏树或越界长度返回 InvalidProjection 或 InvalidConversion；不给出部分列表。被过滤或已短路的后续转换不做额外查询。该限制是迁移校验，不是旧系统的异常类型。

## 对照矩阵

[observe.tsv](observe.tsv) LF 版 SHA-256：`411c9f0c7c5a014f7f00fa8cdb7d3c133a29e12b6a0f7894320132f4eddd6313`。每行一批，五列：

- rows：每两个字符一条登记，先外层再转换；短横表示空批。合成名称按原行号选择，包含大小写、空格和 Unicode；createdAt 为行号整除三，ownsDirectory 为偶数行真。夹具无重复主键。
- projection：按顺序记 D 目录、C 集合观察、F 过滤观察，均附零起行号。
- conversions：实际进入转换的原行号、[单行阶段](PROJECT.md)和结果。例如 `1:DL=null`、`2:DLTPGB=!size`。
- result：ok 或外层异常的 `!行号`。失败批次不等于成功空列表。
- projects：依次记录行号、name、path、linuxPath、sizeBytes、ownsDirectory、projectType、packageHex。包名是未替换的 UTF-16 码元；短横表示空值。竖线分隔记录，仅限该合成字典，不是持久化格式。

| 外层代号 | 观察 |
|---|---|
| 0、! | 非目录、目录检查抛错。 |
| A、Q、B、H、P | 目录、另一个原路径的同键别名、子项、孙项、仅文本前缀相同的兄弟。 |
| C、G、I | 共享目录、斜杠根、内部空间根。 |
| U、F、K、J、R | 两次观察依次为 失败/失败、B/失败、失败/B、B/A、A/B。J 可因自身的早期观察被过滤。 |

| 转换代号 | 观察 |
|---|---|
| g、a、f、r | GENERAL 普通；ANDROID 解除标记、局部不可列；FLUTTER 包名查询失败但可显示；REVERSE 非成对代理项、局部不可列且总数回绕。 |
| e、n、t | 再次检查时已非目录、列表 null、第二个直接子项是暂存名。 |
| d、l、k | 转换时检查目录、列名、判断类型抛错。 |
| x、h、i、m、z | 超出两个根、目标规范化失败、内部根失败、共享根失败、计数过程中长度查询抛错。 |

[Node 校验器](verify-observe.mjs)枚举 15 × 15 种单条组合、外层成对组合的三种转换、转换成对组合的三种外层关系、九组带前后行的 15 种转换、六条综合场景与空批。去重后精确核对 1,708 批、3,515 输入行。Node 另行复算 D/C/F 事件与转换结果；Rust 对照逐行结局、输出次序和每个字段，并单测合成错误与先后遮蔽。

- 外层共 3,410 次目录检查和各 3,015 次 C/F 观察。147 批在目录检查中断，涉及 369 条输入行；另外 1,561 批中 977 批成功但结果为空。
- 其余 3,146 条输入中先过滤 717 条，2,429 次逐行转换共 9,870 个阶段。779 条成功、590 条返回空、1,060 条逐行异常。异常中 240 次列名、256 次大小，其余目录、类型、根外、目标/内部根/共享根规范化各 94 次。

```sh
node --check evidence/verify-observe.mjs
node evidence/verify-observe.mjs /path/to/tianxuan-v0.46.0
cargo test --locked --offline --test observe
cargo test --locked --offline --release --test observe
```

全量离线 Rust 与 ARM64 目标验证命令见 [crate 说明](../README.md)。
