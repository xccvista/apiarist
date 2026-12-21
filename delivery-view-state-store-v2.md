# view_state v2：store.rs 接入 pages 与 v1 兼容 — 交付

## 改动（仅 crates/apiarist-view/src/view_state/store.rs，git diff 共 4 增 1 删）
1. `encode` 的 `json!` 中 `"sessionSort": state.session_sort,` 之后新增 `"pages": encode_pages(&state.pages),`（第 61 行）。
2. `parse` 开头版本判断改为：
   ```rust
   let version = v.get("version")?.as_u64()?;
   if version != 1 && version != VERSION {
       return None;
   }
   ```
   （第 69–72 行）
3. `parse` 结尾 `Some(ViewState { ... })` 中 `session_sort: ...` 之后新增 `pages: parse_pages(v.get("pages")),`（第 112 行）。

## 验收对照
- [x] 已核对：store.rs 含 `encode_pages(&state.pages)`、`if version != 1 && version != VERSION`、`parse_pages(v.get("pages"))`（grep 命中第 61/70/112 行）。
- [x] 已核对：`git diff --stat` 仅 store.rs 一个文件、4 增 1 删；save_to/load_from/sanitize_window/prune_tabs/resolve_active 未出现在 diff 中，原样未动。
- [x] 已核对：diff 中无新增 unwrap/expect/panic/todo/unimplemented，无新增依赖，未改字段语义与 RPC。

## 未做 / 风险
- 未运行 cargo check/clippy/test（任务卡未列定向检查命令；且 `encode_pages`/`parse_pages` 与 `ViewState.pages` 由同批其他卡提供，本工作区尚不存在，编译需待该卡合入后由协调者验证）。
- 未修改其他任何文件。