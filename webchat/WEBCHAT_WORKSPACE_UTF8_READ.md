# WebChat 读取：合法 U+FFFD 和非法字节能产生同一份文本

**不能靠文本或文件大小判断解码是否有损。** 在本次离线 JVM 对照中，下列不同输入字节数相等，宽松读取后都得到一个 U+FFFD。严格解码只接受真正的 U+FFFD。浏览器如果只收到文本，事后无法区分它们。

| 原始字节（十六进制） | 字节数 | 宽松结果 | 严格结果 |
| --- | ---: | --- | --- |
| `ef bf bd` | 3 | U+FFFD | 保留 U+FFFD |
| `ed a0 80` | 3 | U+FFFD | MalformedInputException |
| `ed bf bf` | 3 | U+FFFD | MalformedInputException |
| `f0 90 80` 后立即结束 | 3 | U+FFFD | MalformedInputException |

带前后文也成立：`41 ef bf bd 42` 和 `41 ed a0 80 42` 同为 5 字节，宽松读取后都是 `A�B`。只有前一组能严格解码。把后一组文本重新按 UTF-8 编码，得到前一组字节；**长度不变也可能已失去原始字节**。这与[写入前拒绝未配对 UTF-16 单元](WEBCHAT_WORKSPACE_UTF16_GUARD.md)是不同问题：U+FFFD 本身是合法的 Unicode 标量。

## 两条真实代码路径与本次试验

- [v0.46.0 的 WebChat GET](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L457-L462) 调用 [WorkspaceFileService.kt:67–74](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L67-L74) 的 `file.readText(Charsets.UTF_8)`，只返回 content。列表中的 size 不是解码状态。
- 原生版本化文档走另一条路：[WorkspaceTextDocument.kt:34–41](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceTextDocument.kt#L34-L41) 在得到原始字节时用 `bytes.decodeToString(throwOnInvalidSequence = true)`。实验直接抽取第 39 行该表达式，不走 WebChat，不把严格检查误算成已在旧桥执行。
- 反汇编本地 Kotlin stdlib 的 File.readText，确认委托给以 UTF-8 字符集构造的 InputStreamReader 和 `kotlin.io.TextStreamsKt.readText(Reader)`。实验只将文件流换为 ByteArrayInputStream，再反汇编实验类核对同一构造器和读取调用。每一项用相同合成字节分别执行两条解码路径；严格成功时要求两个字符串相等。宽松文本仅在内存中编码回 UTF-8 与原始字节比较。没有打开真实文件、启动服务、运行界面或改动产品。
- 实测环境为 Temurin 21.0.13.1+2、离线 Kotlin 编译器与 stdlib **2.4.20**；上游声明 **2.4.21**。不把 JVM 对非法序列的替换个数或分组方式推定为 Android ART 或其他版本的结果。

## 有限范围内的完整枚举

[8 组汇总和逐组摘要](WEBCHAT_WORKSPACE_UTF8_DOMAINS.tsv)，[24 项对照](WEBCHAT_WORKSPACE_UTF8_CONTROLS.tsv)。两次独立编译和复跑得到完全相同的表。合计 148,248 次合成流输入，严格通过 80,396 次，抛 MalformedInputException 67,852 次；这 67,852 次经宽松读取再编码后字节均有变化。控制项有意与枚举集合重叠，计数为实验次数，不是互异输入数或实际发生概率。

1. **24 个控制项**：空串、真正的一个或两个 U+FFFD、字面问号与反斜杠文本、表情、BOM、NUL、孤立后续字节、截断、过长编码和内嵌文本等。最后六项分别在 8190、8191、8192 个 ASCII `a` 后拼接 `ef bf bd` 或 `ed a0 80`，三对等长输入都得到相同宽松文本。
2. **256 种单字节、65,536 种双字节**：各序列单独运行，包括纯 ASCII、多字节字符前缀及非法序列。分别严格通过 128、18,304 次。
3. **65,536 种结构化三字节**：首字节 E0–EF，随后两个字节各 80–BF。分为 61,440 个合法标量、2,048 个代理区编码（ED A0–BF 80–BF）、2,048 个过长编码（E0 80–9F 80–BF）。代理区编码全部严格拒绝且宽松得到单个 U+FFFD。不能推论所有错误都替换为一个字符，例如控制项 C0 AF 在本机得到两个。
4. **16,384 个合法四字节标量的不同三字节前缀**：首字节 F0–F4，第二字节 F0 时 90–BF、F4 时 80–8F、其余 80–BF，第三字节 80–BF，到此结束。全部严格拒绝且宽松得到单个 U+FFFD。与上一组代理区编码合计，已实际验证 18,432 种非法三字节输入与真正的 U+FFFD 满足同长度、同宽松文本。未枚举任意长度或任意三、四字节组合。
5. **全部合法四字节标量**：U+10000 至 U+10FFFF 分 512 批，每批 2,048 个升序连续标量。合并单字节合法标量 128 个、双字节中独立的合法双字节标量 1,920 个及三字节合法标量 61,440 个，共覆盖全部 1,112,064 个合法标量。两种解码在这些输入上相等，回编字节保真。

摘要说明：每组按升序字节枚举，控制项按表序，四字节合法标量按上述分批。每个输入的记录为 `原始字节表示、原始字节数、严格结果、宽松 UTF-16 单元数、宽松回编表示、是否与原输入相等、是否恰为单个 U+FFFD`，制表符分隔，UTF-8 编码，每行末尾 LF。空字节用 `-`，不超过 32 字节时用小写十六进制，更长时用 `sha256:` 加原字节摘要。汇总表末列为记录串联的 SHA-256。malformed_same_bytes_count 统计严格拒绝但回编长度相等的次数，不代表内容相等。

## 最低端到端修正（尚未实现）

首选在宿主接触原始字节时严格解码，非法序列不作为可编辑正文返回，明确提示无法无损读取；**合法 U+FFFD 必须保留**。若必须提供有损预览，宿主需返回可信、与这次读取绑定的明确状态，并且不能允许把有损预览当成可无损覆盖的原稿。旧响应没有该状态，不能把缺失当作验证通过。不能由 WebChat 搜索 U+FFFD、比较长度或做重编码猜测损坏。版本冲突仍须[独立处理](WEBCHAT_WORKSPACE_VERSION_AUDIT.md)。

## 复核

| 固定输入 | SHA-256 |
| --- | --- |
| WorkspaceFileService.kt | `343c29b38f041e4c03fcb5657d8820184d4253d99da690859624cebb5f5fabbe` |
| WorkspaceTextDocument.kt | `86587c4d6be83b3666c4640a8668b6fe2121fac8cfe5a6b19ab27c6a69b61e6e` |
| kotlin-compiler-embeddable-2.4.20.jar | `cf97161430683fb9af96dc6a7017ffae1fe8737b80d12eee11f2fe3e76f8ded8` |
| kotlin-stdlib-2.4.20.jar | `2226de463d309d4a5500a481320b3dea515a6981dcae1def531fbc158884e25f` |

可用 `javap -classpath "$STDLIB_JAR" -c -p kotlin.io.FilesKt__FileReadWriteKt` 检查 readText 的委托。下面在 webchat 目录用 Bash、Node 24.24.0、sha256sum 复核捕获结果，不以 JavaScript 代替 JVM 解码。

```sh
set -euo pipefail
printf '%s  %s\n' \
  b0d313c7776cd9cc85be949b3cc31114d920ac5407985aae48c36006121a4320 WEBCHAT_WORKSPACE_UTF8_CONTROLS.tsv \
  64be01adc614b99ad95880f0ba86032ca101201f12ed43b4b1430dd9fb400320 WEBCHAT_WORKSPACE_UTF8_DOMAINS.tsv | sha256sum -c -
node --input-type=module <<'NODE'
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
const hash = data => createHash("sha256").update(data).digest("hex");
function table(suffix) {
  const lines = readFileSync("WEBCHAT_WORKSPACE_UTF8_" + suffix + ".tsv", "utf8").trimEnd().split("\n");
  const [header, ...body] = lines;
  const labels = header.split("\t");
  return body.map(line => Object.fromEntries(line.split("\t").map((value,i) => [labels[i], value])));
}
const controls = table("CONTROLS"), groups = table("DOMAINS");
assert.deepEqual([controls.length,groups.length], [24,8]);
const byId = Object.fromEntries(controls.map(row => [row.case,row]));
const transcript = controls.map(row => Object.values(row).slice(1).join("\t") + "\n").join("");
assert.equal(hash(transcript), groups[0].transcript_sha256);
for (const [a,b] of [
  ["replacement-real","encoded-high"], ["replacement-real","encoded-low"],
  ["replacement-real","truncated-four"], ["embedded-valid","embedded-invalid"],
  ...[8190,8191,8192].map(n => ["offset-"+n+"-valid","offset-"+n+"-invalid"]),
]) {
  const valid = byId[a], malformed = byId[b];
  assert.equal(valid.strict, "ok");
  assert.equal(malformed.strict, "MalformedInputException");
  assert.equal(valid.bytes, malformed.bytes);
  assert.notEqual(valid.input_hex_or_sha256, malformed.input_hex_or_sha256);
  assert.equal(valid.input_hex_or_sha256, valid.loose_reencoded_hex_or_sha256);
  assert.equal(valid.loose_reencoded_hex_or_sha256, malformed.loose_reencoded_hex_or_sha256);
}
const total = key => groups.reduce((n,row) => n + Number(row[key]), 0);
assert.deepEqual(["streams","strict_ok","strict_malformed","loose_changed","legal_scalar_domain"].map(total),
  [148248,80396,67852,67852,1112064]);
for (const row of groups) {
  assert.equal(Number(row.strict_ok) + Number(row.strict_malformed), Number(row.streams));
  assert.equal(row.strict_malformed, row.loose_changed);
}
for (const name of ["surrogate-triples","legal-four-byte-prefix-at-eof"]) {
  const row = groups.find(row => row.domain === name);
  assert.equal(row.streams, row.malformed_single_fffd);
  assert.equal(row.streams, row.malformed_same_bytes_count);
}
console.log("24 controls, 8 groups, 7 equal-length comparisons checked");
NODE
```
