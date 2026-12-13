# WebChat 工作区：孤立代理单元在哪一步改变

**解析器没有拒绝，也没有替换。写入 UTF-8 时发生替换。** 用旧桥实际解析函数和本地 JVM 的 Kotlin 写码实现复现：单独的 `D800` 到 `DFFF`，逐一共 2,048 个，全部在 JSON 解码后保持原码元，全部在写码时变成一个字节 `3f`（问号）。原本的 `?` 也写成 `3f`，事后无法从这一个字节还原原文。这里验证的是内存字节流，**没有**运行服务器、创建工作区文件、触发保存、安装 APK 或测试 Android 运行时。

这补足了[上次仅核对浏览器容量的缺口](WEBCHAT_FLUTTER_WORKSPACE_BOUNDARY.md)。本步是修正前的证据，不修改界面或协议。

## 哪些字节进了哪个函数

1. 固定 [WebChat #18B](WEBCHAT_WORKSPACE_DISCARD_ASSETS.md) 的 [prepareWorkspaceWrite](src/workspaceWrite.ts) 和 [request](src/api.ts#L24-L45)，用内存替身截取序列化后的 body，不发送网络请求。合成路径固定为 `/workspace/demo/a.txt`，封套按顺序为 `path,content,append:false`，空正文占 60 字节。单独高代理单元 `D800` 会被 JSON.stringify 转义成 ASCII 六字节 `5c 75 64 38 30 30`，完整 JSON 占 66 字节。直接对正文调用 TextEncoder 并非本接口的实际线格式。
2. [v0.46.0 旧桥](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L515-L518) 第 70 行 Json 配置及 515–518 行 requestJson 原样提取，465 行读取 body，467 行只取 `body["content"]?.jsonPrimitive?.content.orEmpty()`。以仅含 requestBody 的替身承载封套的 ByteArrayInputStream，模拟 [AndroidHttpServer.kt:204–209](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L204-L209) 已收齐正文的分支。未执行路由、鉴权或路径查找，不能据此断言某个真实文件可写。
3. [WorkspaceFileService.kt:76–90](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceFileService.kt#L76-L90) 检查正文长度，目标条件满足后执行 `temporary.writeText(content, Charsets.UTF_8)`。本机 javap 反汇编确认实际 stdlib 的 File.writeText 委托 `kotlin.io.FilesKt.writeTextImpl(OutputStream, String, Charset)`。直接把同一个方法的输出流换成 ByteArrayOutputStream，其余参数为解析所得正文与 UTF-8；回读则按 UTF-8 解码这些字节。未模拟重命名、覆盖、复制、删除或持久化。宿主 468 行的 `saved:true` 并非对写后内容的逐字校验。
4. 每项核对浏览器计量、原始 JSON 长度与 SHA-256、解析后 UTF-16 原始码元、写出字节、回读码元。读取码元时手工拆为高低字节，不能先用可能替换异常单元的 UTF-16 编码器。两次运行逐字节相同。

## 范围和结果

[逐项合成记录](WEBCHAT_WORKSPACE_UTF16_PROBE.tsv)共 2,094 条。所有封套在两项旧限额内，所有正文都按原码元解析，21 条写码回读相等、2,073 条发生替换。条数不是字符数。表中 `-` 表示空字节串，超过 64 字节的字段用 `sha256:` 和十六进制摘要表示；UTF-16BE 列为无额外 BOM 的原始码元，UTF-8 列为写入内存的实际字节。roundtrip 是回读正文与原文逐单元比较。

| 输入族 | 封套数 | 结果 |
| --- | ---: | --- |
| D800–DBFF 和 DC00–DFFF 各码元独立提交 | 2048 | 每项 66 字节；均变为 `3f` |
| 空串、真正问号、U+FFFD、六字符字面量 `\ud800`、NUL、BOM、表情、混合文本及合法代理首尾四种组合 | 12 | 均无损；U+FFFD 为 `efbfbd`，🙂 为 `f09f9982` |
| 逆序、两高、两低、内嵌、分隔、合法配对两侧及问号/替换字符邻接 | 11 | 只替换未配对的单元 |
| 长度 16383 / 16384 / 16385；每组末尾孤立高或低、8192 码元边界处合法配对或孤立高/低 | 15 | 3 个跨界合法对无损，另外 12 项有损。覆盖本机 stdlib 短串与分块两条分支 |
| BMP 去掉代理区，另按升序分四批覆盖 U+10000–U+10FFFF | 5 | 全部 1,112,064 个合法标量无损。枚举的是每个标量，不是任意字符串排列 |
| 完整 JSON 恰好 2,097,152 字节，末尾分别为孤立高、孤立低、合法表情 | 3 | 前两项有损，配对无损。达到而不超过 HTTP 限额仍不能保证保真 |

## 固定版本和限制

- [标签版本目录](../gradle/libs.versions.toml#L6-L20)声明 Kotlin **2.4.21**、kotlinx-serialization-json **1.11.0**。离线缓存具有同版 JSON 和 core JVM 包；Kotlin 编译器及 stdlib 只有可用的 **2.4.20**，没有用网络补包。JVM 为 Temurin **21.0.13.1+2**，Node **24.24.0**。上述 `3f` 仅为该组合的实测结果，不对未经测试的 2.4.21、Android ART 或某台平板上的替换字节作承诺。
- [HTTP 字节上限](../runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/AndroidHttpServer.kt#L177-L185)与[原生 UTF-16 单元上限](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceManager.kt#L952)仍是 2,097,152 和 4,194,304。这里不是 4 MiB 读取限制、下载或聊天接口测试。
- 仅建议对工作区更新 PUT 的正文增加独立配对检查：不自动替换、删字或重发，保留可编辑草稿、说明风险，改正后由用户手动保存。合法非 BMP 字符、字面问号和真正的替换字符不得据此拒绝。直接调用旧桥的其他客户端仍需另行处理；既有读取路径若已丢失原始字节，无法由这个检查恢复。

| 输入 | SHA-256 |
| --- | --- |
| WebChatBridgeServer.kt | `d877c5c371e152a5b2d12d89366c282816b4d08ea0cd7d37a70ff3e03632f28a` |
| WorkspaceFileService.kt | `343c29b38f041e4c03fcb5657d8820184d4253d99da690859624cebb5f5fabbe` |
| 修正前 src/workspaceWrite.ts | `b6055ba63f95f71610512503c35f30e6497127280971eba202de730b28b7da41` |
| src/api.ts | `3d3e0cbd3bbe8cca5358167098b69cfccf11aa145e6332054a8db4678b01c758` |
| kotlin-compiler-embeddable-2.4.20.jar | `cf97161430683fb9af96dc6a7017ffae1fe8737b80d12eee11f2fe3e76f8ded8` |
| kotlin-stdlib-2.4.20.jar | `2226de463d309d4a5500a481320b3dea515a6981dcae1def531fbc158884e25f` |
| kotlinx-serialization-json-jvm-1.11.0.jar | `563a25b4eb5c9128ae9c2479f3d1a5c44dcd176112b91cf03682e906eba5c935` |
| kotlinx-serialization-core-jvm-1.11.0.jar | `f4a801c647d4351327cd9e1ac4113e2be9ea37a64ab0abae269c25a52e28f35d` |

## 复核证据

以下命令在 webchat 目录用 Bash、Node 24 和 sha256sum 离线核验所有行。它复核已捕获的结果，不重新运行 JVM。复现 JVM 时需按上文固定输入抽取真实函数；不要用 JS 的 JSON.parse 冒充 Kotlin，或用 TextEncoder 冒充 File.writeText。核对委托可用 `javap -classpath "$STDLIB_JAR" -c -p kotlin.io.FilesKt__FileReadWriteKt`。

```sh
set -euo pipefail
table=WEBCHAT_WORKSPACE_UTF16_PROBE.tsv
printf '%s  %s\n' 7be016bc38b04d1ac18e87dd00d41bdfbf0550604b508c204c6117bf7e409e25 "$table" | sha256sum -c -
node --input-type=module - "$table" <<'NODE'
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
const rows = readFileSync(process.argv[2], "utf8").trimEnd().split("\n").slice(1);
const hash = bytes => "sha256:" + createHash("sha256").update(bytes).digest("hex");
const repr = bytes => bytes.length > 64 ? hash(bytes) : bytes.toString("hex") || "-";
const span = (a, b) => {
  let out = "";
  for (let i = a; i < b; i++) out += String.fromCodePoint(i);
  return out;
};
function make(id, field) {
  if (id === "bmp") return span(0, 0xd800) + span(0xe000, 0x10000);
  if (id.startsWith("supplementary-")) {
    const first = 0x10000 + Number(id.at(-1)) * 0x40000;
    return span(first, first + 0x40000);
  }
  const tail = { high: "\ud800", low: "\udfff", pair: "🙂" };
  const [mode, kind, n] = id.split("-");
  if (mode === "end") return "a".repeat(Number(n) - 1) + tail[kind];
  if (mode === "split") return "a".repeat(8191) +
    ({ high: "\ud800x", low: "x\udfff", pair: "🙂" })[kind] + "b".repeat(Number(n) - 8193);
  if (mode === "exact") return "a".repeat(2097152 - 60 - (n === "pair" ? 4 : 6)) +
    (n === "low" ? "\udc00" : tail[n]);
  if (mode === "lone") return String.fromCharCode(parseInt(kind, 16));
  return field === "-" ? "" : Buffer.from(field, "hex").swap16().toString("utf16le");
}
const names = new Set();
let loss = 0, scalars = 0;
for (const row of rows) {
  const [id, bytes, count, input, parsed, encoded, same] = row.split("\t");
  names.add(id);
  const content = make(id, input);
  const body = { path: "/workspace/demo/a.txt", content, append: false };
  assert.equal(Buffer.byteLength(JSON.stringify(body)), Number(bytes), id);
  assert.equal(content.length, Number(count), id);
  assert.equal(repr(Buffer.from(content, "utf16le").swap16()), input, id);
  assert.equal(parsed, input, id);
  assert.equal(repr(Buffer.from(content.replace(/\p{Cs}/gu, "?"))), encoded, id);
  assert.equal(String(content.isWellFormed()), same, id);
  if (same === "false") loss++;
  if (id === "bmp" || id.startsWith("supplementary-")) scalars += [...content].length;
}
for (let i = 0xd800; i <= 0xdfff; i++) assert(names.has("lone-" + i.toString(16)));
assert.deepEqual([rows.length, names.size, loss, scalars], [2094, 2094, 2073, 1112064]);
console.log("2094 rows, 2048 singletons, 1112064 legal scalar values checked");
NODE
```
