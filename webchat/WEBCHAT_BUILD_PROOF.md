# WebChat 静态资源复核：v0.46.0

**结论：JavaScript 和 CSS 内容一致，但整个目录不能逐字节复现。** 在未接入 React 的情况下，新增任务事件检查只参与编译和测试；它没有进入生成的网页脚本。这一结果只比较源码仓库里的静态文件，不代表已检查签名 APK、平板或真实网络服务。

## 对照范围

- 基线：[4fd6a503b33ec1888824957bfdbbd71735716024](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024/webchat)，对照目录为同提交的 [app/src/main/assets/webchat](https://github.com/xiaozhe7772222/tianxuan/tree/4fd6a503b33ec1888824957bfdbbd71735716024/app/src/main/assets/webchat)。
- 变更：[检查点 1](https://github.com/xiaozhe7772222/tianxuan/commit/ed48adc) 中的 `src/taskEventGate.ts` 和 `tests/taskEventGate.test.ts`，加入同一基线的独立 WebChat 副本。
- 云端环境：Linux、Node 24.24.0、pnpm 10.28.0、TypeScript 5.9.2、Vite 7.1.7。使用仓库的 [package.json](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/package.json) 和冻结的 [pnpm-lock.yaml](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/pnpm-lock.yaml)，安装时禁用依赖脚本。锁文件 SHA-256：`da9721ea679286828e3e7cce1cb9c302667a0311fcdaf378c74d92da7ec61e2f`。

## 实测结果

| 副本 | 单元测试 | 编译与构建 | 目录对比 |
| --- | --- | --- | --- |
| 未修改基线 | 4 项通过 | `pnpm build` 通过（含 `tsc --noEmit`） | 生成下表的 Linux 输出 |
| 基线加检查点 1 | 12 项通过，0 项失败或跳过 | `pnpm typecheck` 与 `pnpm build` 通过 | 和未修改基线的三个生产文件逐字节相同 |
| 基线仅将源 `index.html` 改成 CRLF | 不重复计入 | 构建通过 | HTML 变为 757 字节，脚本名仍不同 |
| 基线仅将源 HTML 与 CSS 改成 CRLF | 不重复计入 | 构建通过 | 与上一项相同 |
| 基线 22 个 WebChat 文件全部改成 CRLF | 不重复计入 | 构建通过 | 与上一项相同 |

| 目录 | 文件 | 字节 | SHA-256 |
| --- | --- | ---: | --- |
| 仓库 | `assets/index-BUyJ-AEA.js` | 230727 | `bae722ff44d124c4f30d80652375a864d7be3aec298f6cd60e452424e3e4293b` |
| Linux | `assets/index-CdJkARdg.js` | 230727 | `bae722ff44d124c4f30d80652375a864d7be3aec298f6cd60e452424e3e4293b` |
| 两者 | `assets/index-Y1f61e-E.css` | 33313 | `9c3d8fc54e1362ab7b7bd476b4b249a4221405368c13788e211269fefb12169d` |
| 仓库 | `index.html` | 757 | `685ad5c36b1afa9bd48c71a3f4603e75613e9a2f0b5d164fa3bf0b90728d57c1` |
| Linux | `index.html` | 742 | `489aef55834748ec4810eb42e9ca45903b6422c663f05c967afab448deecea21` |
| 三种 CRLF 对照 | `index.html` | 757 | `80bdc84ef5622ceef0261ce392de60583960165c89eef5a0c6a194ed00ecf951` |

仓库和各构建目录都包含一份 HTML、一个 JS、一个 CSS。每个 HTML 都引用本目录实际存在的资源。
仓库 HTML 比 Linux 输出多 15 个回车字节，其中 `#root` 行末有一次 `CR CR LF`。
仅为定位差异，在内存里替换确切的脚本引用并移除回车后，两份 HTML 相同。
CRLF 对照无需移除回车，只替换脚本引用即可相同。**脚本文件名为何不同尚未确定**，不能仅归因于换行符。

## 如何复查

在独立检出的两个 `webchat/` 目录分别操作。需保证 Node、pnpm 和锁文件版本如上，不向 `app/` 写入：

```sh
corepack pnpm install --frozen-lockfile --ignore-scripts
corepack pnpm test
corepack pnpm typecheck
corepack pnpm build
(cd dist && sha256sum index.html assets/*)
(cd ../app/src/main/assets/webchat && sha256sum index.html assets/*)
```

复查额外的换行对照时，从干净源副本起步，仅把所列输入的每个 LF 换为 CRLF，避免对构建产物或依赖目录做转换。下面的只读检查只针对本提交的三个文件，断言允许的差异，不能当作以后放宽字节校验的通用规则：

```python
from pathlib import Path

pack = Path("../app/src/main/assets/webchat")
dist = Path("dist")
js1, js2 = "assets/index-BUyJ-AEA.js", "assets/index-CdJkARdg.js"
css = "assets/index-Y1f61e-E.css"

def check(root, js):
    names = {p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file()}
    assert names == {"index.html", js, css}
    page = (root / "index.html").read_bytes()
    for ref in [js, css]:
        assert page.count(("./" + ref).encode()) == 1
    return page

page1, page2 = check(pack, js1), check(dist, js2)
assert (pack / js1).read_bytes() == (dist / js2).read_bytes()
assert (pack / css).read_bytes() == (dist / css).read_bytes()
assert page1.replace(js1.encode(), js2.encode()).replace(b"\r", b"") == page2
```

## 发布边界

[生产构建配置](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/webchat/vite.config.ts) 将结果写入 `dist/`。
[Android 宿主](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/runtime/src/main/java/top/wkbin/tianxuan/runtime/webchat/WebChatBridgeServer.kt#L180-L196) 使用 APK 中的 `webchat/` 静态资源。
[预览版](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/.github/workflows/tianxuandev-build.yml) 和 [正式版](https://github.com/xiaozhe7772222/tianxuan/blob/4fd6a503b33ec1888824957bfdbbd71735716024/.github/workflows/release.yml) 两个工作流没有独立的 WebChat 构建及同步步骤。
因此，接入实时入口后还需按固定环境重新构建，把同一批输出作为整体打包，逐项核对 APK 内的相对路径、引用和字节摘要，最后在平板复测并发会话与审批。这里没有替换已提交资产，也没有触发发布。
