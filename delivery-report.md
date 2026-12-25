# 交付报告：修复执行收尾窗口重复派发竞态

## 修改文件
仅 `crates/apiarist-core/src/orchestrator/dispatch.rs`（158 行 → 189 行，< 300 行）。

## 修改内容

### 1. 收尾顺序调整（内存占位释放晚于数据库状态推进）
- **fail_prep 闭包**（现第 75–79 行）：顺序改为 `heartbeat.abort()` → `engine.fail_execution(&task, msg)` → `engine.executing.lock_recover().remove(&task.id)`。
- **正常收尾段**（现第 159–166 行）：先 `engine.settle_execution(&task, &result, worker_session.as_ref().map(|s| s.id.clone()))`，再 `engine.executing.lock_recover().remove(&task.id)`。
- 两处均补充中文注释说明「先落库推进状态、再释放内存占位」的原因（防收尾窗口内 tick 用旧 running 快照重复派发）。

### 2. 启动前 DB 状态与 epoch 硬校验（现第 36–62 行）
在 `tokio::spawn(async move { ... })` 闭包最前面（`spawn_lease_keeper` 与 `isolation::prepare` 之前）新增：

```rust
match engine.store.get_task(&task.id) {
    Ok(Some(cur)) if cur.status == "running" && cur.epoch == task.epoch => {}
    Ok(Some(cur)) => { /* remove executing + log::info! 中文日志 + return */ }
    Ok(None)      => { /* remove executing + log::info! 中文日志 + return */ }
    Err(e)        => { /* remove executing + log::warn! 中文警告含 e + return，不调 fail_execution */ }
}
```

- 仅当 DB 当前行 `status == "running"` 且 `epoch == task.epoch` 才继续原有流程。
- 不匹配 / 不存在 / 查询出错三种情况均：摘 `executing` 占位、输出中文日志、立即 return，不建 worktree、不建 session、不调 `worker.execute`。
- `Err` 分支保守不执行，不调 `fail_execution`（避免误判别人正在正常执行的任务为 failed）。

### 3. 编译约束遵守情况
- 闭包内全部使用 `engine.*`，未直接引用 `self`。
- 锁操作沿用文件已有的 `lock_recover()`（`use crate::sync_ext::MutexExt` 已存在）。
- 零新增 `unwrap()` / `expect()` / `panic!` / `todo!` / `unimplemented!` / `unsafe`；未改任何函数签名；未新增依赖。

## 实际运行的命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test -p apiarist-core --lib orchestrator::tests` | 0 | **49 passed; 0 failed**; 0 ignored; 1025 filtered out; finished in 12.95s |
| `cargo fmt -p apiarist-core -- --check` | 0 | 通过，无需格式化 |
| `git status --short` | 0 | 仅 ` M crates/apiarist-core/src/orchestrator/dispatch.rs` |
| `(Get-Content crates/apiarist-core/src/orchestrator/dispatch.rs).Count` | — | **189 行**（< 300） |

## 自检清单
- [x] 只有 dispatch.rs 被修改（git status 确认）
- [x] fail_prep 与正常收尾均先落库（fail_execution / settle_execution）再 remove executing
- [x] spawn 闭包最前面用 `engine.store.get_task` 校验 status==running 且 epoch 匹配，不匹配则 remove executing 并 return
- [x] 闭包内使用 engine 而非 self；零新增 unwrap/expect/panic/unsafe
- [x] 文件 189 行 < 300 行
- [x] 定向测试通过（49/49），fmt --check 通过