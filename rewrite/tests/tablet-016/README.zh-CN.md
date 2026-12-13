# 0.1.6 真机验收单：着色前后，同一份示例

**这里只校验记录，不接设备、不采集图片。** 只看独立示例 `src/main.rs`。无障碍树能读文字和状态，不能据此断言字形颜色。五份样本都是合成或静态输入。

1. **核身份、核前台。** [原包](../../build-evidence/ide-preview-a99442f/README.zh-CN.md) 为 `top.wkbin.tianxuan.rewrite` 0.1.6（7），SHA-256 `5499c69268a147d1e357f483eafa890fc7fc911a9b044c6732c4045f7f259aa2`。与 0.1.5 等长同签，须单独确认安装摘要。OPD2413、API 36，已解锁，前台 FlutterActivity 和层级唯一归属目标包，示例零标签、打开 0 / 保存修改 0。熄屏、锁屏、其他前台或不确定即停，不唤醒、不解锁、不抢前台；不看其他应用。
2. **打开并目视。** 快速打开 → src → main.rs。一个干净标签，打开 1 / 保存修改 0。第一行 `fn` 红色粗体，`main` 紫色；第二行 `println` 保持正文色，字符串中的 `TianXuan` 深蓝。只看未选中字形，不用光标、选区底色或搜索高亮代替。固定明亮词法器的 UTF-16 半开区间为 [0,2)、[3,7)、[25,47)，第三段含引号；不要求逐像素同色。
3. **查找与复核。** `in` 第 1 行第 6 列 → 下一处第 2 行第 7 列 → 再下一处回首项 → 上一处回末项。`ide` 0/0，`IDE` 1/1。关查找后选区 [35,38)，52 字符和末尾 LF 不变，仍干净、打开 1 / 保存修改 0。再目视上述四处；最后查看“编辑器选项”只读行“语法着色：明亮”。不改正文、不保存、不复制。
4. **缺证据就记缺失。** 两次视觉记录分别允许用户目视 `user-visual`、复核者目视 `reviewer-visual` 或已获准且仅含上述合成字形的受控裁剪复核 `reviewed-crop`。只有两次均为用户目视才记录用户自报看到。只有 `ui-automator` 时颜色必须为 null，任一次缺失均不能通过。看见错误记失败；看不清不猜。仅记各步不同的脱敏记录摘要，不传入截图、原始界面树、正文、自由描述、个人标识、路径或凭据。

## 离线重放（Linux、Bash、Node 24）

```sh
node --test rewrite/tests/tablet-{013,014,015,016}/verify.test.mjs
T=rewrite/tests/tablet-016
node "$T/verify.mjs" < "$T/fixtures/accessibility-only.ndjson"                 # 2，缺两处视觉证据
node "$T/verify.mjs" --apk "$APK_016" < "$T/fixtures/complete.ndjson"          # 2，仍为合成
node "$T/verify.mjs" --apk "$APK_015" < "$T/fixtures/complete.ndjson"          # 1，同长度旧包
```

[完整样本](fixtures/complete.ndjson)与[只有无障碍证据](fixtures/accessibility-only.ndjson)示范 16 个观测点。沿用 [0.1.5](../tablet-015/README.zh-CN.md) 的紧凑 UTF-8 NDJSON、毫秒 UTC、随机会话及进程/示例别名。前后状态须同时绑定每个交互和两次视觉观察；输入前 `stop`、尝试失败 `failed` 均立即终止。自报物理记录的视觉行 source 与 method 须相同。每步 proof 为不同的 64 位小写十六进制摘要；静态回执、菜单状态与截图均不能自动证明用户亲眼看到。

退出 0 仅代表自报物理记录完整自洽且本地归档字节吻合，不是独立验机、验图、验签或授权。1 为矛盾或归档不符；2 为静态、合成、未完成、停止、缺归档或缺视觉证据（`missing-visual-evidence`）；3 为物理格式明确记载失败。此路径不验真实工作区、保存回读、运行时或完整迁移。
