# Android 单文件选择通道：隔离编译与内存验收

**不在应用构建中。** 这是能编译、能转为 DEX 的 Android/Flutter 边界候选，不是已安装功能。
没有修改 Gradle、清单、Flutter 工作台或应用入口。没有安装/启动 APK，没有调用设备选择器或真实提供方。
测试不加载 Android 框架，只向同一通道注入自有内存字节、假消息端、活动事件及可控输入流。

固定应用基线 `a99442fafe6ebd22ba3c7df84490cd64cc01891f`（0.1.6+7）；
[Dart 及 JVM 编码依据](../android_single_review/README.zh-CN.md) 固定在
`48ac2a00a9d161c9fdc643061e8fef59f1686c79`。本目录没有 SDK、jar、密钥或编译产物。

## 代码边界

- `AndroidSelectionPlugin.java`：独立 `FlutterPlugin + ActivityAware`。绑定当前活动的结果监听器，
  解绑或配置变化时移除监听器、注销通道、撤销待办。构造时要求宿主预先核准的**本地提供方 authority 和包名**，
  不接受由方法参数或回调自报的允许名单。本次未配置任何真实提供方。
- `SelectionChannel.java`：使用 Flutter 官方 `BinaryMessenger`、`StandardMethodCodec`；
  确认、选择、后台读取、回主线程出示依次门控。取消、超时、解绑和晚到响应只完成原请求一次。
  同一进程内每次绑定得到新代号；Android 请求号使用独立审阅区间 `0x6000..0x6fff`，耗尽即拒绝，不回绕。
- `SelectionChannelTest.java`：直接运行上述通道和 `AndroidSelectionPlugin.Gate` 的纯判断。
  没有伪造真实 Android 授权成功。原生对话框、系统调用和提供方身份查询仅做编译与 DEX 引用核验。

## 用户动作与数据

1. 收到有效选择请求仅显示确认框。活动必须存活且有焦点；只有点击“选择文件”才启动
   `ACTION_GET_CONTENT` + `CATEGORY_OPENABLE` + `text/*`，
   `EXTRA_LOCAL_ONLY=true`、`EXTRA_ALLOW_MULTIPLE=false`。
   无目录、写入、持久授权或额外存储权限申请。拒绝或取消不触发输入。
2. 只消费当前活动的未结请求号与单个 `RESULT_OK` 结果，且只领取一次。
   结果 flags 必须恰为临时读位；拒绝 ClipData、EXTRA_STREAM、其他协议、非固定 authority、
   用户信息、端口、查询、片段、树、目录、虚拟文档、未知或非文本 MIME。
   这是故意收窄的子集，部分正常提供方也可能被拒绝。
3. Android 端核对固定包名、非本应用、与平台签名匹配、当前 URI 读权及 `isDocumentUri`。
   查询只请求 MIME、文档标志和大小，要求单行；打开前再次核对提供方与读权。
   只以 `openFileDescriptor(uri, "r", signal)` 打开。不把 URI 拼成路径。
   平台签名和 `LOCAL_ONLY` 均不能单独证明来源本地；宿主的独立核准仍为必要前提。
4. 已知长度必须在 0 至 4,194,304 内；元数据、可得的描述符长度和实际 EOF 必须相符。
   未知长度仍限 4 MiB，按最多 65,536 字节分块，再以 1 字节检查增长。
   拒绝空块、异常计数、NUL、非法 UTF-8、读错和关闭失败。只返回原始有效正文，保留 BOM、CRLF、空文件。
5. 读线程独立于 UI。整个请求 120 秒超时；停止时先标记过期并中断工作线程，
   另起一次取消任务调用 `CancellationSignal.cancel` 与单次关闭。进程内只有一个读取槽；
   若提供方不响应取消，后续读取失败而不排队。不能保证强制停止阻塞的外部实现。
   已排到主线程的旧结果仍需匹配原请求对象。取消不等于已关闭系统选择器或撤回系统授予的临时权限。

## 协议

通道名 `top.wkbin.tianxuan.review/selectedText.v1`。只接受不超过 64 字节的规范方法调用，
以官方 codec 生成的精确字节比对，不解析任意嵌套参数。自定义数字均为大端。

| 方法 | 参数 | 响应 |
| --- | --- | --- |
| `selectedText.binding.v1` | null | 5 字节：版本 1 + 4 字节非零绑定代号。不会打开选择器。 |
| `selectedText.read.v1` | 上述 5 字节 + 2 字节非零递增请求号 | 原 7 字节 + 1 字节状态 + 仅成功时的正文。 |
| `selectedText.cancel.v1` | 要取消的原 7 字节 | 布尔值，表示是否匹配并取消；原读取请求另收到取消状态。 |

状态沿用前一合同：0 文本、1 取消、2 拒绝、3 超限、4 非文本、5 长度变化、6 失败。
无效调用、错误代号或重放读请求返回空平台回复，不是空文件。响应不附 URI、路径、文件名、提供方信息或异常详情。
正文自身不做字符串替换。绑定和取消是本候选新增的方法，未接入 Dart 生产入口。

## 离线复跑

从仓库根运行；预先具备本地 JDK 21、Android SDK 37.1、Build Tools 37.0.0 和 Flutter 3.50.3。
`ANDROID_HOME`、`FLUTTER_ROOT` 指向已有 SDK。所有生成物放在独占临时目录。

```bash
set -euo pipefail
r="$PWD/ops/android_picker_channel_review"
a="$ANDROID_HOME/platforms/android-37.1/android.jar"
b="$ANDROID_HOME/build-tools/37.0.0"
f="$FLUTTER_ROOT/bin/cache/artifacts/engine/android-arm64-release/flutter.jar"
t=$(mktemp -d)
mkdir "$t"/{core,tests,dex,boot}
jc=(java -XX:-UsePerfData -m jdk.compiler/com.sun.tools.javac.Main -proc:none -encoding UTF-8)
sources=("$r/SelectionChannel.java" "$r/AndroidSelectionPlugin.java")
sha256sum "$a" "$f" "$b/lib/d8.jar" "$b/core-lambda-stubs.jar"
"${jc[@]}" -source 17 -target 17 -cp "$a:$f" -d "$t/core" "${sources[@]}"
"${jc[@]}" -source 17 -target 17 -cp "$a:$f" -d "$t/tests" "$r/"*.java
run=(java -XX:-UsePerfData -Xmx128m -cp "$t/tests:$f" top.wkbin.tianxuan.review.picker.SelectionChannelTest)
"${run[@]}" | tee "$t/tests.log"
for i in $(seq 1 20); do "${run[@]}" | cmp "$t/tests.log" -; done
mapfile -t classes < <(find "$t/core" -type f -name '*.class' | sort)
java -XX:-UsePerfData -Xmx512m -cp "$b/lib/d8.jar" com.android.tools.r8.D8 \
  --min-api 29 --lib "$a" --classpath "$f" --output "$t/dex" "${classes[@]}"
"$b/dexdump" -d "$t/dex/classes.dex" > "$t/adapter.dis"
grep -F 'Landroid/app/Activity;.startActivityForResult:' "$t/adapter.dis"
grep -F 'Landroid/content/ContentResolver;.openFileDescriptor:' "$t/adapter.dis"
grep -F 'Landroid/os/CancellationSignal;.cancel:' "$t/adapter.dis"
if grep -Eq 'SelectionChannelTest|takePersistableUriPermission|openOutputStream|grantUriPermission|requestPermissions|android.intent.action.OPEN_DOCUMENT_TREE' "$t/adapter.dis"; then exit 1; fi
"${jc[@]}" -source 8 -target 8 -bootclasspath "$a:$b/core-lambda-stubs.jar" -cp "$f" -d "$t/boot" "${sources[@]}"
sha256sum "$t/tests.log" "$t/dex/classes.dex"
```

JDK 21 本机没有 `--release 17` 的配置。主编译使用 `-source 17 -target 17`，会提示系统模块路径未指定；
额外的 SDK bootclasspath 编译只检查 Android 所给的 Java API，使用旧的 8 级选项并会收到过时提示，不作为 DEX 输入。

| 本次依据 | SHA-256 |
| --- | --- |
| Android 37.1 `android.jar` | `d827b4304f0144ad6332f7a236ccf0659f6bd845f5ba739db475d9e822272c85` |
| Flutter arm64-release `flutter.jar` | `c5c0dfb94cab86e14211b1a7724f1c81187750f04aeb8fa235633bb7c34c686c` |
| `d8.jar` | `a26ee56252adcff6752c379ae255a0ad538ebec60189e078ec6855487107637d` |
| `core-lambda-stubs.jar` | `54b19ebb0b9a0345fdb1b929a1bdc99fd49954e97b3624be0e79e04fa386d05f` |
| 25 项测试标准输出 | `aa6a5d39d4319351355bb35b2d3cd2eb975c3c013d4a757f84cdca7912db4d50` |
| 本次临时 DEX（仅记录，不要求跨工具链相同） | `0a50eba4e56003f689950088e719b1021e7de5b14e6ebdece561fa0b0ae97170` |

主适配器 12 个 class 经 D8（min API 29）成功生成临时 DEX，不含测试类。25/25 合成测试通过，
20 次独立 JVM 重跑标准输出完全一致；包括阻塞中取消、关闭后才发布、解绑、读槽耗尽、迟到主线程通知和 4 MiB+1。

**仍需独立验收**：提供方固定身份及本地性、Android 实际 flags 与窗口生命周期、应用内用户手势和取消联动、
进程重启后旧结果、与其他插件请求号协调、真实文件更换、内存峰值及 APK。不能据此声称已读取平板文件或已验证系统授权。
