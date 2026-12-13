# 已登记系统标识：Rust → Node 只读格式回归

这是**测试夹具**，不启动 chroot，不请求权限，不探测平板，不开启服务或读取设备文件。只核验一个能力：`read_registered_os_release_id`。即使 supported，也只证明编码器报告匹配了已登记的系统标识；不等于获准执行、已经进入来宾、取得 Root、识别工作区权限或环境健康。执行路径另用专门的验收回执。

[固定 runtime-core 快照](https://github.com/xiaozhe7772222/tianxuan/tree/c05e425e690cae261aad461293728b847b1e0961/rust/runtime-core) 的 29 个文件均与本次隔离副本逐字节比对。Rust 1.85.1 离线执行 `chroot_read_receipts` 三项测试通过，用真实编码器的合成样例重生成 17 行、3,265 字节，逐字节等于该快照的 [原始夹具](https://github.com/xiaozhe7772222/tianxuan/blob/c05e425e690cae261aad461293728b847b1e0961/rust/runtime-core/tests/fixtures/chroot-read-v1.ndjson)。本目录冻结同一份无设备数据的副本，供两个分支独立测试。SHA-256：`9cd9b572dc2ddea0624767eb0af178b0f884254c5c6d22c236888b47789c9032`。

## 本地验证

Node.js 24 原生模块，无 npm 安装。CLI 只接受冻结的合成集合，不用于上传或检查私人记录。

```sh
node --test registered-read.test.mjs
node registered-read.mjs chroot-read-v1.ndjson
```

另有同一固定提交的 Rust 树时，可以独立生成、验证，不执行任何真实系统探测：

```sh
cargo test --manifest-path "$RUNTIME_CORE/Cargo.toml" --locked --offline --test chroot_read_receipts
cargo run --manifest-path "$RUNTIME_CORE/Cargo.toml" --quiet --locked --offline --example chroot_read_receipts > "$TMPDIR/registered-read.generated.ndjson"
cmp chroot-read-v1.ndjson "$TMPDIR/registered-read.generated.ndjson"
node registered-read.mjs "$TMPDIR/registered-read.generated.ndjson"
```

`RUNTIME_CORE` 指向上述快照的 rust/runtime-core，`TMPDIR` 仅用本次专属、空白的临时目录。不要把私人回执写进夹具。成功仅输出条数、大小、摘要及范围，失败仅输出固定拒绝码，均不回显路径或身份字段。

## 逐字段检查的范围

- 每条为紧凑且无需转义的 ASCII JSON，不含 LF 最多 640 字节。合成集合用 LF 分隔，末行也有 LF。拒绝改写、丢失、重复、插入、重排或截断任意行。单条 decode 是 Rust 编码器的严格测试格式，不要求所有通用 JSON 消费者只接受这种空白风格。
- 顶层只允许 schema、capability、status、verifiedBackend、identity、reason。1 个 supported 的来源是 registered_chroot，reason 为 null；4 个 missing、12 个 denied 的 verifiedBackend 和 identity 均为 null，原因按各自集合精确区分。当前集合全部枚举值见 [registered-read.mjs](registered-read.mjs)。
- identity 只允许 registrationLabel、distroId、osId、rootfs、release。标签、应用发行版 ID、来宾 ID 分别最多 64、32、64 个 ASCII 字节；首字母为小写字母或数字，后续还可有短横线、下划线，仅来宾 ID 可含点。两种 ID 不强行匹配。
- rootfs 和 release 分别含 device、inode，仅 release 另含 source（etc 或 usr_lib）。以规范十进制字符串校验 u64，inode 非零；不经 Number 转换，不把不同对象号舍入为同一个值；目录与文件对象不得相同。
- `projection` 是合成消费者的测试对照，并非接入 UI 的代码。外部绑定的登记身份八个叶字段必须全部一致，非零轮次必须仍然有效；轮次不是回执字段，不能从正文猜出。过期、错配、格式错误或失败不能沿用成功。无论何种情形，activeBackend、root、shizuku、workspaceRead、workspaceWrite、commandExecution、pty、health 全部保留 null。外部宿主仍需独立验证登记、授权、时效、对象归属、签名与实际执行能力。
