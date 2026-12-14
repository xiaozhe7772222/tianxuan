# 只读选择器：哪些宿主信号能作为证据

**当前没有一条从已核准原生宿主到 Dart 的事前核验链。入口继续关闭。**
这里按实际源码追踪信号，不是接线方案、安装记录或 Android 运行结果。
即使选择器能回传正文，也不能据此补齐事前条件。

## 六个入口字段

`P03:64–105` 要求同一轮、同一控制器的六个值，`P03:113–120` 还核对工作区信号和消息端对象。下表区分“如果将来有可信宿主，能核对什么”
与“现有候选已经做了什么”。接口名与行号在文末的固定源码索引中。

| 字段 | 可用信号与不能推出的结论 |
| --- | --- |
| `applicationVerified` | D01 的应用 ID 与签名配置是构建输入。A05:1353–1359,11516–11534 的证书匹配考虑轮换历史，命中不等于当前唯一签署者，更不等于某个已验签 APK 的字节身份。P01:200–209 比较平台和提供方，不是核验本应用。 |
| `chooserApproved` | P01:151–158 发隐式 GET_CONTENT。A05:7997–8026 的解析可能只找到分派界面而非最终承接者。后到的结果发送方即使可见，也不能回填事前选择器身份。 |
| `providerApproved` | P01:40–47 只校验预置名称格式。P01:200–242 在返回后按 authority 解析并检查包及签名关系（A05:7530–7550,8597–8615）。这不证明本地存储、不证明是谁启动或返回选择，也不能替代事前核准来源。 |
| `pluginRegistered` | F03:129–162,209–217 先按类入表，再回调引擎与活动；`has` 只看键。P01:111–124 安装监听失败会关闭通道。F07:192–231、F08:110–141 同名 handler 可被覆盖或移除。存在类记录不证明该实例仍拥有处理器。P05 的空回复不等于已确认插件缺失。 |
| `activityAttached` | F03:317–400 绑定、配置重建和普通解绑分开；F02:748–789 先清理与插件解绑，再视配置发送 Dart 生命周期。P01:49–73,127–140 的活动存活和主窗焦点不是同一个条件。F04:39–45,54–115 的 resumed 综合最近焦点与状态，既不是插件挂接，也不是每次解绑的唯一信号。 |
| `attachment` | P02:27–28,77–90,112–115 使用进程内静态计数器创建代号，binding 回复只含版本与代号，不含上述五项。P03:131–150 要求解绑时主动退休；P04:192–218、P05:262–301 的前台和前后代号检查只能否决过期结果，不能从首次点击后的回复反推事前代号。 |

## 三个会改变接线判断的事实

### 1. 监听器返回 true 不是独占

A01:9723–9752、7751–7755 的普通 Activity 路径进入三参回调。
F01:924–929 → F02:968–982 → [F03:421–425,772–779](https://github.com/flutter/flutter/blob/493b58a7f990b9f69491a0116208c713946ece77/engine/src/flutter/shell/platform/android/io/flutter/embedding/engine/FlutterEngineConnectionRegistry.java#L772-L779)
的调用链把同一份结果传给监听器集合的快照，每轮先调用监听器再合并消费标记，不会因前者已消费而跳过后者。
F09:36–47 的参数只有请求码、结果码、Intent。F02:971–981 还会为详细日志拼接结果；
F10:14–16,40–44 有调试及日志级别条件，不能据此声称实际已输出任何 URI。

F05:425–434 在自动插件条件之外加入内建 [ProcessTextPlugin](https://github.com/flutter/flutter/blob/493b58a7f990b9f69491a0116208c713946ece77/engine/src/flutter/shell/platform/android/io/flutter/plugin/text/ProcessTextPlugin.java#L92-L111)。
F06:92–111,142–154,181–195 用回调对象的 hashCode 作请求码并查表；没有排除
P02:149–177 自行分配的 0x6000 至 0x6fff。故“预留区间”不是跨插件隔离证明。
**未观察到实际冲突**。若不能确认唯一归属，不应据请求码单独放行读取。

### 2. 结果发送者、启动者和文档提供方是三个角色

- API 35 起，[Activity.getCurrentCaller](https://developer.android.com/reference/android/app/Activity#getCurrentCaller())
  只在指定回调内有效。A01:7424–7454,7732–7755,9739–9752 在启用相应框架功能的普通路径
  临时设置调用者。上述 Flutter 转发是同步调用；P01:160–165 没有取此信号。
  不能在 P02 异步读线程补取。A01:7284–7307 的 getCallingPackage 指向本活动回传结果的接收方。
- [A06:3538–3555](https://android.googlesource.com/platform/frameworks/base/+/94b4c163b7dfe5ce3607f7bb8456f9573f7de57d/services/core/java/com/android/server/wm/ActivityRecord.java#3538)
  为结果发送方记录的分享位是 false。A07:774–824,852–892 对调用者令牌有效性及身份可见性另作判断。
  Android 17 的直接启动规则（A01:7330–7359）看**被查询活动本身**的 resultTo 与 launchedFromUid；
  本应用启动了选择器，不代表本应用自身是为返回结果而被直接启动的。普通不同 UID 应用不能预设
  能看到发送者包名或 UID；null、无效 UID 或不可用必须保留为未知。API 29–34 不具备该回调信号。
- [ComponentCaller.checkContentUriPermission](https://developer.android.com/reference/android/app/ComponentCaller#checkContentUriPermission(android.net.Uri,int))
  检查的是**发送方**在框架记录该次 Intent 时的访问情况（A02:126–160、A08:104–180）。
  A07:831–849 先要求查询方本身有对应模式的访问能力。只读应用不能借查询发送方写权来证明自身无写权；
  异常不是否定证据，也不能为检查再申请写权。

### 3. 临时权的有效期不等于一次选择

A06:3538–3570 先按结果授权记录处理，再投递或排队。到 P01:160–165 时已不是授权前基线。
[A01:7205–7216](https://android.googlesource.com/platform/frameworks/base/+/94b4c163b7dfe5ce3607f7bb8456f9573f7de57d/core/java/android/app/Activity.java#7205)
说明结果附带的 URI 权可叠加，接收活动未结束时可跨进程死亡或临时销毁存续。
A06:4058–4080,4927–4932,5341–5346 的记录清理不同于 Flutter 解绑、关闭预览或发出取消。
A09:955–1015,1596–1627 对目标 UID 查精确或前缀记录，A10:103–105,121–154,266–304 还区分不同持有来源。
因此**不持久取权、不再使用、系统已失效**必须分别记录。

P01:207–208 仅检查当前显式读权。A03:2666–2686、A04:7691–7744 区分显式检查和
[API 35 起的完整检查](https://developer.android.com/reference/android/content/Context#checkContentUriPermissionFull(android.net.Uri,int,int,int))；
后者还考虑提供方的一般访问能力（A09:1553–1585,1814–1825）。
两者均不返回手势编号或授权前状态；仅检查读不能断言没有写权，当前读允许也不能证明来源是本轮。
没有独立同轮基线时，授权来源、实际无写与失效时间仍未证实。

## 固定输入与离线复算

四个目录只含公开源文件。不要混用两个产品树；不要把依赖源码放进产品。

| 索引 / 临时目录 | 本次核对的来源 |
| --- | --- |
| P / `pr8/` | [分支检查点 140ecdb9e1b46e5f03f4e950ff5b524b2429c95d](https://github.com/xiaozhe7772222/tianxuan/tree/140ecdb9e1b46e5f03f4e950ff5b524b2429c95d)。其 tablet_app 仅 4 个跟踪文件，不是整包；Java 只在 ops。 |
| D / `preview/` | [0.1.10+11 对照 ac9883508685717e4e490009c24c1fcad10776c1](https://github.com/xiaozhe7772222/tianxuan/tree/ac9883508685717e4e490009c24c1fcad10776c1/tablet_app)。D01 min 29、target 37、compile 37.1；D02 默认 FlutterActivity；D03 未挂选择器。 |
| F / `flutter/` | Flutter 3.50.3，取 `engine/src/flutter/shell/platform/android/io/flutter/` 下的相对路径。框架 493b58a7f990b9f69491a0116208c713946ece77 与引擎 95122026668d749d712dbdb069255e7385e5029f 的该子树均为 21db43127e049a284098aef4986ce8625145a77a。 |
| A / `aosp/` | [platform/frameworks/base 的 android-17.0.0_r1](https://android.googlesource.com/platform/frameworks/base/+/94b4c163b7dfe5ce3607f7bb8456f9573f7de57d/)，核对公开标签指向和五个目录树中的 10 个 blob。不是厂商 ROM 或全部 API 级源码。 |

在独立目录按清单放置四组固定版本的原始源码（保留换行，无符号链接）。
核验器不下载、不运行被查代码。只核对选定文件和行段，不证明调用实际发生或 APK 包含这些依赖。

```bash
# 在仓库根取得脚本路径；在仅含上述四组公开源码的复核目录执行核验
check="$PWD/ops/tablet_picker_framework/verify-source.mjs"
node "$check" --list  # ID、Git blob、相对路径、闭区间
(cd "${SOURCE_STAGE:?请先指定复核目录}" && node "$check" --verify)
```

Node 24.24.0 离线核验 28 个文件、87 段。每个文件的清单行及选中源码行按顺序以 LF 结尾，
合并 SHA-256 为 `51228257c9facd840e835e40eca3f1245c26b9ef69cb60b4c5f3c78e3c3c7b16`。
独立副本逐件改动一字节，28/28 均拒绝；缺失输入、两种错误调用、区间偏移与重叠均拒绝，恢复后通过。
未运行 Android、宿主、设备或文件选择。
