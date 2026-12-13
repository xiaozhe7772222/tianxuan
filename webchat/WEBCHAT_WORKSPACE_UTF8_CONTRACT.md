# 只对原始字节做严格校验：工作区的离线前置合同

[旧 JVM 对照](WEBCHAT_WORKSPACE_UTF8_READ.md)中，`ef bf bd` 与 `ed a0 80` 都可能被宽松读取成 U+FFFD；前者是合法字符，后者不是有效 UTF-8。本步把判断放在**能拿到原始字节的一侧**。不让浏览器从字符、文件长度、大小变化或旧 HTTP 正文反推读取状态。

本步只新增 [TypeScript 模拟宿主](tests/contracts/workspaceUtf8.ts)、[测试](tests/workspaceUtf8.test.ts)与本文档。只有一个合成内存缓冲区；不接入现有页面、HTTP 服务、文件系统、平板或 Flutter，不定义正式协议。没有为旧客户端新增验证能力。

## 最小约束

| 步骤 | 模拟行为 | 失败时 |
| --- | --- | --- |
| 原始输入 | 从 Uint8Array 复制独立字节，保留视图的真实范围；无路径、项目或网络参数 | 不是字节数组则不创建模拟文件 |
| open | 在读取字节上限内，用 UTF-8 严格解码，`fatal: true` 禁止替换，`ignoreBOM: true` 不吞掉开头的 U+FEFF | 超限、无法验证或非法编码均不交出正文，不用替换文本兜底 |
| editorText | 只有该实例签发并仍属于当前代的对象才可换取文本。空串是合法文本，null 表示未获验证 | 旧 `{content}`、`{saved:true}`、自称 verified 或 checked 的记录、复制品、另一实例或过期对象都不可编辑 |
| stage | 对已签发的读取重查当前源字节、当前代和当时的文本，再检查新稿。拒绝孤立 UTF-16 单元，保留合法 U+FFFD、BOM、空串、控制字符及原有换行 | 无效输入、已变更的源、超限或无法重新打开的结果均不改变内存内容。失败不自动重试 |
| 测试驱动 | 仅供合成测试替换原始字节或查看副本和累计暂存数；不会把原始字节作为编辑器响应 | 同文本替换或 A→B→A 也更换代。暂存成功后原凭据失效，旧决定不可重放 |

模拟采用本地对象身份和 WeakMap，并不把对象序列化为可用凭据。不能移植为“响应里写 checked 就可信”。`staged` 仅表示内存副本已更新，不等于宿主写盘、授权、提交回执或跨进程原子比较交换。真实系统仍需持有原始字节的宿主严格拒绝非法原文，或提供可信、绑定本次读取且禁止有损覆盖的明确状态，并在提交时重新核验。

**边界区分。** 复用[已有常量](tests/contracts/workspaceBoundary.ts#L6-L17)：原始文件 4,194,304 字节，草稿 4,194,304 个 UTF-16 单元。另按[原生版本化文档](../runtime/src/main/java/top/wkbin/tianxuan/runtime/WorkspaceTextDocument.kt#L86-L93)要求编码结果仍可在读取字节上限内重新打开。这是测试合同，不是旧 WebChat 写入分支已有的保证。正式浏览器仍受完整 JSON 2,097,152 字节独立限制。模拟暂存不表示可以发送该正文，也不表示 UTF-8 合法的所有数据都适合当文本编辑。

## 验证记录

在 webchat 目录使用冻结依赖、Node 24.24.0、TypeScript 5.9.2、Vite 7.1.7：

```sh
node --experimental-strip-types --test tests/workspaceUtf8.test.ts
node --experimental-strip-types --test tests/*.test.ts
node node_modules/typescript/bin/tsc --noEmit
node node_modules/typescript/bin/tsc --noEmit --strict --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM --skipLibCheck tests/contracts/*.ts
node node_modules/vite/bin/vite.js build --outDir dist-proof
diff -r dist-proof ../app/src/main/assets/webchat
```

- 聚焦 11/11，全量 229/229，零跳过，两项类型检查通过。第一次全量测试副本缺少原有静态资产夹具；原样补齐[前版资源](WEBCHAT_WORKSPACE_NOTICE_ASSETS.md)后重跑通过。独立构建转换 46 个模块，三份产物逐字节不变，不需要额外同步。
- 包括 256 种单字节、65,536 种双字节、65,536 种结构化三字节、16,384 种合法四字节的截断前缀，以及全部补充平面标量。合计覆盖全部 1,112,064 个合法标量。另核对全部 2,048 个未配对草稿码元、等长非法替换、非法原文不得被合法新稿覆盖、同文本重绑、复制与伪造、外部缓冲区别名和容量边界。
- 在七个独立临时副本中分别引入宽松替换、吞掉 BOM、信任旧载荷、跳过当前原文重查、只比较文本、允许自动替换孤立单元、保留外部字节别名。每个错误都触发对应的失败断言。临时变体不进入本分支。

### 将上一步 JVM 的 24 个对照直接交给本合同

以下命令只读取仓库内的**合成证据表**，不读取用户文件。按原始十六进制或确定性偏移构造输入，复核 JVM 对照结果。12 项允许同文暂存且字节不变，12 项拒绝进入编辑和暂存。不是通过解析已损坏的响应恢复原文。

```sh
node --experimental-strip-types --input-type=module <<'NODE'
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { limits } from "./tests/contracts/workspaceBoundary.ts";
import { syntheticUtf8File } from "./tests/contracts/workspaceUtf8.ts";
const source = readFileSync("WEBCHAT_WORKSPACE_UTF8_CONTROLS.tsv", "utf8");
const sha = b => createHash("sha256").update(b).digest("hex");
assert.equal(sha(source), "b0d313c7776cd9cc85be949b3cc31114d920ac5407985aae48c36006121a4320");
let ok = 0, denied = 0;
for (const line of source.trimEnd().split("\n").slice(1)) {
  const [id, repr, size, strict] = line.split("\t");
  let bytes;
  if (id.startsWith("offset-")) {
    const [, n, type] = id.split("-");
    bytes = Buffer.concat([Buffer.alloc(Number(n), 0x61),
      Buffer.from(type === "valid" ? "efbfbd" : "eda080", "hex")]);
    assert.equal("sha256:" + sha(bytes), repr);
  } else bytes = Buffer.from(repr === "-" ? "" : repr, "hex");
  assert.equal(bytes.length, Number(size));
  const { boundary, fixture } = syntheticUtf8File(bytes, limits);
  const token = boundary.open(), text = boundary.editorText(token);
  if (strict === "ok") {
    assert.equal(typeof text, "string", id);
    assert.equal(boundary.stage(token, text), "staged", id);
    ok++;
  } else {
    assert.equal(strict, "MalformedInputException");
    assert.equal(text, null, id);
    assert.equal(boundary.stage(token, "valid"), "unverified-read", id);
    assert.equal(fixture.stages(), 0);
    denied++;
  }
  assert.deepEqual(Buffer.from(fixture.bytes()), bytes, id);
}
assert.deepEqual([ok, denied], [12, 12]);
console.log("24 JVM controls: 12 unchanged; 12 not editable or writable");
NODE
```
