# 交付：view_state v2 类型（PageState / ProjectPages / ViewState.pages）

## 改动范围
- 唯一改动文件：`crates/apiarist-view/src/view_state/types.rs`（47 行 → 104 行，+59 / -2）。
- `git status --porcelain` 仅显示该文件为 ` M`，无其他文件被触碰。

## 四处编辑（均已落盘）
| 步骤 | 位置 | 内容 |
|---|---|---|
| a | 第 3 行（文档注释之后） | 新增 `use std::collections::BTreeMap;` |
| b | 第 5-6 行 | 注释改为「encode 恒写 2；parse 兼容读 1（v1 无 pages 字段）…」；`pub const VERSION: u64 = 2;` |
| c | 第 29-80 行（`pub struct ViewState` 之前） | 插入 `PageKind` / `PageState` + `impl PageState::workspace()` / `ProjectPages` + `impl ProjectPages::workspace_only()`，每个定义前各一行 `///` 文档注释，代码与卡片逐字一致 |
| d | 第 102-103 行（`session_sort` 之后） | `/// 按项目 id 的页面集（ADR 0039）…` + `pub pages: BTreeMap<String, ProjectPages>,` |

## 验收对照
- [x] **已核对** — 含 `pub const VERSION: u64 = 2;`（第 6 行）、`pub enum PageKind`（31）、`pub struct PageState`（38）、`pub struct ProjectPages`（67）、`pub pages: BTreeMap<String, ProjectPages>,`（103）。
- [x] **已核对** — `pub fn workspace() -> Self`（51）与 `pub fn workspace_only() -> Self`（74）均存在；全文无 `unwrap()` / `expect()` / `panic!` / `todo!` / `unimplemented!`，无新增 unsafe、无新增依赖。
- [x] **已核对** — `WindowRect`（20-27：x/y/w/h）与 `ViewState` 原 7 字段（tabs / active / window / event_cursor / inspector_collapsed / session_list_collapsed / session_sort）逐字保留，派生仍为 `#[derive(Clone, Debug, Default, PartialEq, Eq)]`。

## 未运行的检查（不报通过）
- 未执行 `cargo check` / `cargo test` / 全量回归（任务卡未列出定向检查，批末由协调者执行）。

## 下游影响（只读核查，未改动）
新增字段使 4 处**完整**结构体字面量缺 `pages`，编译会报 E0063，需后续卡片补齐：
- `crates/apiarist-view/src/view_state/store.rs:92`（parse 构造，v1 兼容读应填 `BTreeMap::new()`）
- `crates/apiarist-view/src/ui/app/view_state_sync.rs:29`（save 构造）
- `crates/apiarist-view/src/view_state/tests.rs:160`、`:189`（两处测试构造）
- `crates/apiarist-view/src/ui/tests_workbench.rs:90` 用了 `..Default::default()`，不受影响。
