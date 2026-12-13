# 只读宿主适配试验：活句柄与当前入口

**只在 Unix 集成测试中编译，不进入预览或生产库。** 本次把已打开的合成文件句柄与宿主独立提供的当前入口元数据送入[限时回执](GATED_RECEIPT.zh-CN.md)。核心反例：把已打开的目录或文件改名，再在原位置放同内容的新对象。原句柄仍能指向旧对象，光凭相同发行版 ID 不能确认当前入口。

基线 `93b06c34946f273198b208d25fdc497077730eb5` 的 runtime-core 树 `0798cc7c5cffb79ee626b543f0cfacdc5c1e756b`。原 45 个文件不改。已有 `chroot_probe::probe` 对借用句柄读数，返回独立 Report；`registered_target::Guard` 只比观察；`gated_receipt::Gate` 接受同轮响应，但没有负责取得真实句柄的字节。这里使用原 `Handles` 和 Gate，不调旧 probe、不把 Report 当输入，也不做第二次内容读。

## 路径与接线边界

- [测试适配器](tests/support/registered_host_adapter.rs)只借用固定目录和文件的 `&File`，接收宿主 `Frame` 并产生 Gate 的 `Snapshot`。没有路径参数、查找、另开文件、写入、命令、授权申请、授权策略或系统设置。
- [夹具与测试](tests/registered_host_adapter.rs)只在 Cargo 为集成测试提供的 `CARGO_TARGET_TMPDIR` 下创建独占子目录，权限请求为 0700，重名跳过。固定自建的 guest、etc 或 usr/lib 和 os-release；不搜寻现有根目录或设备。仅夹具创建、写入、换名、制造内部链接和移除合成数据。退出时先比较测试目录与自己保留的目录句柄，类型或对象号不一致不删除；不清除整个 Cargo 临时目录。
- 压测过程假设临时父目录可信且没有不受控的并发写者。固定路径逐级检查和清理前的身份比较**不是**生产环境的原子防替换机制。文件系统对象和定位读是真实主机操作，登记、授权状态、观察序号、时刻及文件内容全是合成值。

## 一轮的检查点

| 顺序 | 输入和动作 | 失败处理 |
| --- | --- | --- |
| 绑定 | 显式登记、独立 Generation、只读 Handles、当前帧、排他截止时间 | 交原 Gate/Guard 校验，不能换同名来源或复用已消费的代。 |
| Begin | 新独立帧开始一轮，淘汰旧结果 | 不再取得后续帧或读取正文。 |
| BeforeRead | 用第二份独立观察再次核对同代、授权轮次、序号、时刻、持有对象、入口及文件版本 | 此处撤权、换轮次、入口替换或过期时内容读取次数为零。 |
| 定位读 | 只对已持有的文件调用一次 `read_at(buf, 0)`，长度来自已核版本且不超过 8192；不改变调用方游标 | 短读或失败为 Unreadable，不以有效前缀表示通过；未模拟内核短读。 |
| AfterRead 与交付 | 第三份帧和采集时刻、实际一次内容观察、单独的交付时刻，经原 Gate 接受 | 此时发生变化，即使读到预期 ID 也不能出示。 |
| current | 每次出示再交一份独立新帧，借用 v1 文本，不再读取正文 | 入口变化、撤权或已知失效立即拒绝。本同步适配器只保留第一次失效原因，再次调用不重取帧、不重复读取。 |

每帧的 `generation / serial / at_ms / selection / access` 由测试宿主提供，适配器不推断授权。宿主只在明确范围内提供 `current` 的目录与文件入口元数据；未提供时适配器也不查持有句柄。查不到或链接数为零视为 Missing，其他元数据错误或 inode 为零视为 Unverified，未解析链接为 Indirect。目录、普通文件及其他对象分别归类。两端文件身份与长度、mtime 秒和纳秒、ctime 秒和纳秒均一致才保留版本。入口元数据不从原句柄或登记复制。

真实接入仍须可信宿主确认只读打开方式、实际授权、同一命名空间、规范归属及并发隔离，确保每帧和时间新鲜，在失效时主动清空显示；测试没有实现这些宿主保证。未进入 chroot，不代表设备已支持、应用已获授权或整个运行环境可用。

## 离线复现

在此 crate 使用 Rust 1.85.1 和支持符号链接的 Unix 主机，指定独立、可丢弃的 Cargo 构建目录。Android 仅类型检查。

```sh
export CARGO_TARGET_DIR="$(mktemp -d)"
cargo fmt --check
cargo test --locked --offline --test registered_host_adapter -- --test-threads=1
cargo test --locked --offline --release --test registered_host_adapter -- --test-threads=4
cargo clippy --locked --offline --test registered_host_adapter -- -D warnings
cargo check --locked --offline --target aarch64-linux-android --test registered_host_adapter
test -z "$(find "$CARGO_TARGET_DIR/tmp" -mindepth 1 -maxdepth 1 -name 'tx-metadata-*' -print -quit)"
```

调试串行与发布四线程各 14/14，Clippy 和 ARM64 测试类型检查通过，测试后独占夹具目录零残留。覆盖两个指定来源、原游标不动、同名跨实例句柄、未提供当前入口、目录/文件在三个观察点和显示前替换、同 inode 改长度、撤权及换轮次、已出示后失效、缺失不回退、已删除但仍持有的文件、最终与中间链接、缺 ID/歧义/错误 ID、8192 与 8193 字节边界及读前过期。计数器记录适配器 API 定位读调用次数，不是系统调用跟踪。
