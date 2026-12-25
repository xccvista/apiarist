# 交付报告：修复核对迟到失败与残留账本守卫

## 修改文件
仅 `crates/apiarist-core/src/orchestrator/task_verify.rs`（+25 行，无删除；`git diff --stat` 确认 1 file changed, 25 insertions(+)）。

## 修改点摘要

### 1. `record_verify_failure` 开头新增迟到守卫（缺口1）
在写 `verify_ledger` 与 emit 任何事件之前，先 `self.store.get_task(&task.id)` 查询数据库最新任务行：

- `Err(e)`：`log::warn!("核对失败记录前查询任务状态出错（task={}）: {e}", task.id)` 后立即 `return`（不写账本、不发事件，无 unwrap）。
- `Ok(None)`：`self.verify_ledger.lock_recover().remove(&ledger_key(&task.id, task.epoch))` 后立即 `return`，不 emit 任何事件。
- `Ok(Some(cur))` 且 `cur.status != "verifying" || cur.epoch != task.epoch`：同样先 remove 对应 `ledger_key` 再 `return`，严禁 emit `task.verify_retry` / `task.verify_stalled`。
- 仅当 `Ok(Some(cur))` 且 `cur.status == "verifying"` 且 `cur.epoch == task.epoch` 时，继续执行原有退避记账与事件发送逻辑（该部分逐字未动）。

### 2. `settle_verifying` 的 `Ok(false)` 分支新增账本清理（缺口2）
保留原注释「期间已被取消或人工裁决：不覆盖，也不补发终态事件。」，新增：
```rust
self.verify_ledger
    .lock_recover()
    .remove(&ledger_key(&task.id, task.epoch));
```
`Ok(true)` 与 `Err(e)` 分支未改动；不覆盖终态、不发终态事件的语义不变。

### 约束遵守
- 两个函数名与参数签名完全未变；锁均用文件已导入的 `lock_recover()`；未新增依赖；未新增 unwrap/expect/panic/todo/unimplemented/unsafe。
- 未修改任何测试文件、其他源码、Cargo.toml 或文档。

## 实际运行的检查命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test -p apiarist-core --lib task_verify` | 0 | **11 passed; 0 failed**; 0 ignored; 1063 filtered out（含 `unknown_and_err_backoff_then_stall_keeping_task_verifying`、`late_snapshot_change_cannot_be_overwritten_by_inflight_verifier`、`new_epoch_verifies_despite_stalled_old_epoch_in_same_ledger` 等既有用例，全部通过） |
| `cargo fmt -p apiarist-core -- --check` | 0 | 通过，无需格式化 |
| `python scripts/unwrap_scan.py --gate` | 0 | 门禁通过：生产代码零 panic 点（0 个文件命中） |
| `(Get-Content crates/apiarist-core/src/orchestrator/task_verify.rs).Count` | — | **274 行**（< 300，原 249 行） |
| `git status --short` / `git diff --stat` | 0 | 仅 `crates/apiarist-core/src/orchestrator/task_verify.rs` 一个文件被修改 |

## 未运行的检查项
- 全量 `--workspace` 测试、全量 clippy（任务卡明确禁止）。
- 未执行任何 git commit / checkout / reset / restore。
