# 合成游标的首错与清理确认

**只改来源端。** [旧接口](src/stream.rs) `scan_stream` 仍返回原来的 `Result<Counts, Reject>`。新入口 `scan_report` 在**同一次**合成扫描里同时保留首错和清理判定。二选一调用，不能先用旧方法再用新方法重试同一轮。两者共用原有授权、时钟、取列与清理路径，不增协议、时窗、权限、UI、IPC 或真实资源操作。

[上一检查点的动作 02/11、07/15](../workspace-summary-reply/CHAIN.md)分别有相同的首错。若只看旧返回值，无法区分哪些尝试需要保持无结果。上一检查点的测试通过另外检查模拟清理回执解决；这里把该区别留在来源端。不表示旧 APK 曾经发送了不该发送的东西。

| `first_error()` | `closure()` | 消费一次 `retain()` 的结果 |
|---|---|---|
| 无 | `Confirmed` | `Some(Ok(三项计数))` |
| `InvalidCell`、`TooManyRows`、`Failed` 三类之一 | `Confirmed` | `Some(Err(该首错))`，仅为合成链中普通故障的本地候选 |
| 其他首错 | `Confirmed` | `None` |
| 任意 | `NotAcquired` 或 `Unconfirmed(原因)` | `None` |

`NotAcquired` 指没有接管清理义务，包含开始前拒绝与未获得资源。`Confirmed` 要求关闭回执及最终宿主观察都验证通过。`Unconfirmed` 可能是没有回执、模拟关闭失败，或最后一次核验超时、失焦、串轮等，不表示已知资源一定没有关闭。清理失效与永久关闭绑定不是同一概念，沿用原有判定。若扫描本身已失败，清理首错不能覆盖原始首错；若扫描成功但清理未确认，报告也不保留成功计数。

两个诊断均只供来源端核对。**None 必须保持无结果，不能补成不可用包，更不能补成 0/0/0。** 得到候选不是发送、展示、重放或文件操作的许可。没有增加跨轮持久状态、传递原行或导出诊断。

## 先复现，再修正

[相同的两条测试](tests/report.rs)在未改源码时先走“只按首错筛选”的负对照，均在应为 None 处失败。切换 `observe` 的函数体后通过，动作、清理回执、预期及断言未改。[状态测试](tests/retention.rs)再交叉检查 11 类扫描与 12 种清理组合，共 132 组，逐项核对原接口结果、报告首错、清理判定、候选和下一轮状态。只有两种成功与上表三类普通错误，在确认关闭时保留。另测未接管、错误投影、失效后迟到的关闭、双入口复用。

在本目录使用 Rust 1.85.1 离线复验，无需重跑大规模组合：

```sh
cargo fmt --all -- --check
cargo test --locked --offline --lib --test report --test retention
cargo test --locked --offline --release --lib --test report --test retention
cargo test --locked --offline --doc
cargo clippy --locked --offline --all-targets -- -D warnings
cargo clippy --locked --offline --target aarch64-linux-android --lib -- -D warnings
cargo build --locked --offline --target aarch64-linux-android --release --lib
cargo test --locked --offline --manifest-path ../workspace-summary-reply/Cargo.toml --test chain
```

### 可选：精确还原先前的失败

下列命令要求本地已有父提交的两个源码 blob。只在新建临时目录中复原原始负对照，核验源码 Git ID，并确认**两次都是预期的值断言失败**，而非编译或环境错误。负对照不编入默认测试，也不改当前源码。

```sh
set -eu
export GIT_NO_LAZY_FETCH=1
old=4a5c8f9e87e87a4e5ce252d5c9a9faaa468a8363
tmp=$(mktemp -d)
git show "$old:rust/workspace-summary-source/src/lib.rs" > "$tmp/lib.rs"
git show "$old:rust/workspace-summary-source/src/stream.rs" > "$tmp/stream.rs"
test "$(git hash-object "$tmp/lib.rs")" = 66cf11a9b6dd12e45a8e0971bb5701792e6bfc84
test "$(git hash-object "$tmp/stream.rs")" = e54a29c45ca5e29b0fb9a4bb929e303b0493255f
sed '/^fn observe(/q' tests/report.rs > "$tmp/red.rs"
cat >> "$tmp/red.rs" <<'RS'
    let primary = owner.scan_stream(AT, decision, opening);
    // Negative control: what a primary-only candidate projection would do
    // when the caller cannot inspect a separate cleanup receipt.
    let retained = match primary {
        Ok(_) | Err(Reject::InvalidCell | Reject::TooManyRows | Reject::Failed) => Some(primary),
        Err(_) => None,
    };
    Observed {
        first: primary.err(),
        retained,
    }
}

RS
sed -n '/^fn run(/,$p' tests/report.rs >> "$tmp/red.rs"
test "$(git hash-object "$tmp/red.rs")" = 6b35b19c369e47e0247ad6689512c6add39c954a
rustc --edition=2021 --crate-name tianxuan_workspace_summary_source --crate-type rlib "$tmp/lib.rs" -o "$tmp/libprior.rlib"
rustc --edition=2021 --test "$tmp/red.rs" --extern tianxuan_workspace_summary_source="$tmp/libprior.rlib" -o "$tmp/red"
code=0
"$tmp/red" --test-threads=1 > "$tmp/red.log" 2>&1 || code=$?
test "$code" = 101
grep -F 'left: Some(Err(InvalidCell))' "$tmp/red.log"
grep -F 'left: Some(Err(Failed))' "$tmp/red.log"
test "$(grep -c 'right: None' "$tmp/red.log")" = 2
grep -F 'test result: FAILED. 0 passed; 2 failed;' "$tmp/red.log"
```
