# 交付：view_state v2 — mod.rs 注册 pages 模块

## 改动范围
- 唯一改动文件：`crates/apiarist-view/src/view_state/mod.rs`（10 行 → 12 行，+2 行，无删除/无改写既有行）

## 改动后全文
```rust
//! 视图态：data_dir/view-state.json。

mod pages;
mod store;
mod types;

#[cfg(test)]
mod tests;

pub use pages::*;
pub use store::*;
pub use types::*;
```

## 验收对照
- [x] 已核对 — mod.rs 含 `mod pages;`（第 3 行，位于 `mod store;` 之前）与 `pub use pages::*;`（第 10 行，位于 `pub use store::*;` 之前）。
- [x] 已核对 — 其余行原样保留：首行文档注释、`mod store;`、`mod types;`、空行、`#[cfg(test)]`、`（第 7-8 行）与 `mod tests;`、`pub use store::*;`、`pub use types::*;` 均未改动（read_file 复核 + git diff 仅显示 2 处新增）。
- [x] 已核对 — 未改其他文件：`git status --porcelain` 输出仅 ` M crates/apiarist-view/src/view_state/mod.rs`。

## 未运行的检查（诚实声明）
- 未运行 `cargo check` / `cargo test`：本卡为并发 fanout 批次，`crates/apiarist-view/src/view_state/pages.rs` 由同批兄弟卡创建，当前目录仅有 `mod.rs / types.rs / store.rs / tests.rs`，此刻编译必然因缺 `pages` 模块文件失败，结果无意义。任务卡亦未列出定向检查项。编译验证留待批末协调者全量回归。

## 风险/备注
- 若兄弟卡未产出 `pages.rs`，本改动会使 `apiarist-view` 编译失败（`mod pages;` 找不到文件）。这是本卡的预期依赖，非本卡缺陷。
- 未新增依赖、未改字段语义、未改 RPC；无 unwrap/expect/panic/todo/unimplemented。
