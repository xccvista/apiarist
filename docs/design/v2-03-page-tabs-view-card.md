# V2-03/V2-08 · O25 页面标签与文件页视图卡（第一批：view-state v2 与页面栏 / 文件页只读）

日期：2026-12-20 · 状态：**已执行（第一批，2026-12-22）**（`view_state` v2、页面栏与文件页只读已落；三视图 / 编辑 / 浏览器页为后续卡） · 依据：[ADR 0039](../decisions/0039-page-tabs-and-markdown-editing.md)、[开发指南](../requirements/development-guide.md) FR-SHELL-11 / FR-SHELL-13 / O25、[V2 契约](../requirements/ui-v2-contract.md) V2-03 / V2-08、[V2.20 §2](../requirements/ui-v2.20.md)

> 本卡原为任务卡；2026-12-22 第一批已执行（记录见 §11），三视图 / 编辑 / 浏览器页仍为后续卡。按[协作指南](../../CONTRIBUTING.md) §2 模板与 §1 隔离要求执行：开发隔离在独立 worktree（分支 `agent/V2-03-page-tabs`），不直接改主线工作区；动 Rust 前先加载 `.agents/skills/rust-best-practices/SKILL.md`，补测试前按 `apiarist-test-case-design` 出用例清单并遵守 [Rust 测试规范](rust-test-authoring-spec.md)。

## 1. 目标 / 非目标

- **目标**：按 ADR 0039 D1 / D2 / D4 落视图侧第一批：`view-state.json` 升 v2（按项目 `pages` + `activePage`，旧 v1 缺字段按默认工作台恢复，保留既有会话 tab / 窗口几何 / 游标 / 折叠 / 排序字段）；新增项目级页面栏（工作台固定不可关闭；文件页 `file:<assetId>` 以资产 id 为稳定标识、可多开、再次打开同一资产定位已有页）；文件页正文改走内核 `asset/read`（不再由视图直接 `std::fs::read_to_string`）；关闭未保存页确认、切项目页面隔离、隐藏页不响应 `Ctrl+S`。
- **非目标**（后续卡）：Markdown 原文 / 分栏 / 预览三视图与滚动联动、选段引用、「同步到编辑稿」与 `asset/save` 冲突界面（FR-SHELL-13 后半）；内置浏览器页（ADR 0036，探针暂缓）；页面标签与未保存草稿跨重启恢复（ADR 0039 D4 首期不跨重启）；Skill/Spec 编辑稿；不改内核 RPC 与 `asset/update` 语义；不改会话 tab（`tabs` / `active`）语义。

## 2. 基线与输入（2026-12-20 回读）

| 项 | 事实 | 证据 |
|---|---|---|
| 视图态 v1 | `VERSION = 1`；`ViewState { tabs, active, window, event_cursor, inspector_collapsed, session_list_collapsed, session_sort }`；`parse` 要求 `version == 1` 否则整份忽略；无页面标签 / 文件页状态 | `crates/apiarist-view/src/view_state/{types.rs,store.rs}` |
| 视图态测试 | 现有用例含 `parse_rejects_unknown_version_and_garbage`（断言 `version:2` 被拒），升 v2 时必须同步改为 v2 接受、v1 兼容、未知版本拒绝 | `view_state/tests.rs:28-32` |
| 文档区现状 | 会话区顶部文档 tab（资产 id，不持久化）；`open_doc_tab` / `close_doc_tab`；正文 `render_doc_body` 直接 `std::fs::read_to_string(&path)`，无 `asset/read` | `ui/types/doc.rs:8-16`、`ui/app/modal.rs:7-24`、`ui/app/doc_view_state.rs:14,96-118` |
| 持久化入口 | `persist_view_state` 组装 `ViewState` 写盘；无头测试由 `view_state_writable` 关闭写盘；启动恢复由 `main.rs:82` `view_state::load()` 与 `pending_view_state` / `view_state_applied` 驱动 | `ui/app/doc_view_state.rs:210-232`、`ui/apiarist_view.rs:270-276`、`main.rs:82` |
| 内核读取契约（已落） | `asset/read {assetId}` → `{assetId, path, content, contentHash, updatedAt}`；按磁盘字节算摘要；拒绝非文本 / 缺失 / 墓碑 / 超 2MB / 非 UTF-8，返回中文错误 | `crates/apiarist-core/src/assets/text_io.rs:105-160`、`endpoint/dispatch/asset.rs` |
| 资产与编辑 | 资产页内联编辑仍走旧 `asset/update`（无守卫，本卡不改）；`asset_preview_text` 读盘仅用于资产页预览（本卡不改资产页语义，文件页不得复用直接读盘） | `ui/app/asset_edit.rs:8-70` |
| 项目上下文 | 当前项目在 `active_project`；切项目走 `project.rs` / `project_switch.rs` | `ui/app/project.rs:118` |
| 无头测试基座 | `UiHarness` + `Scene` + `FakeKernel`（按方法查表回值、`saw_call_with` 记账）；场景 JSON 现有 01–29；选择器契约 `ui/test_selectors.rs` | `ui/tests_harness/`、`tests/ui/scenarios/` |

## 3. 范围 / 禁区

- **只改**：`crates/apiarist-view/src/view_state/`（v2 类型、编解码、旧 v1 恢复与测试）、`ui/types/`（页面状态类型）、`ui/app/` 页面栏 / 文件页渲染与动作（超 300 行按职责拆目录）、`ui/apiarist_view.rs`（仅最小字段挂载，注意已 299 行）、`ui/test_selectors.rs`、`ui/tests_harness/scene.rs`、`tests/ui/scenarios/31-page-tabs-file.json`、视图测试、`docs/requirements/ui-specification.md` §7.1 与 `development-guide.md` FR-SHELL-11 / FR-SHELL-13 证据同步。
- **禁区**：不改内核 RPC / 表；不让文件页直接读盘或写盘；不引入浏览器 / webview 依赖；不实现 Markdown 三视图与保存；不改会话 tab 恢复语义；新代码不写 `rgb(常量)`；生产代码零 `unwrap()` / `expect()` / `panic!` / `unsafe`；单文件 < 300 行。

## 4. 数据模型（`view-state.json` v2）

```json
{
  "version": 2,
  "tabs": ["session-id"],
  "active": "session-id",
  "window": { "x": 0, "y": 0, "w": 1280, "h": 800 },
  "eventCursor": 18,
  "inspectorCollapsed": false,
  "sessionListCollapsed": false,
  "sessionSort": "active",
  "pages": {
    "<projectId>": {
      "activePage": "file:<assetId>",
      "pages": [
        { "id": "workspace", "kind": "workspace" },
        {
          "id": "file:<assetId>",
          "kind": "file",
          "assetId": "<assetId>",
          "path": "/abs/path.md",
          "contentHash": "<64-hex>",
          "updatedAt": 1790000000000,
          "viewMode": "source",
          "dirty": false
        }
      ]
    }
  }
}
```

- 落盘键沿用现有 camelCase（`activePage`；ADR 0039 正文以 `active_page` 指同一字段）；缺字段一律按默认处理。
- **版本兼容**：`parse` 接受 `version = 2`；读到 `version = 1` 时按旧字段解析 `tabs/active/window/eventCursor/inspectorCollapsed/sessionListCollapsed/sessionSort`，`pages` 为空（各项目缺省即默认工作台）；其他版本整份忽略（`None`），沿用「可重建，不做迁移」策略。`encode` 一律写 `version = 2`。
- **页面身份**：`workspace` 固定不可关闭；`file:<assetId>` 以资产 id 为稳定标识，再次打开同一资产定位已有页；同名不同资产是不同页。`browser:<id>` 仅保留容器类型位，本卡不渲染。
- **每页状态（首期最小集）**：文件页存 `assetId`、`path`、打开时 `contentHash` / `updatedAt`（`asset/read` 回包）、`viewMode`（固定 `source`，后续三视图扩展）、`dirty`（首期恒 `false`，为后续编辑预留）。草稿正文、选区、滚动等留在视图内存，不落盘、不跨重启（ADR 0039 D4）。
- **裁剪与默认**：读取后按当前项目 `active_project` 取对应项目页面集；项目无记录或 `pages` 损坏时回落 `[workspace]` + `activePage = "workspace"`；`activePage` 不在列表内回落第一个（工作台）；`pages` 中非 `workspace` / `file:<id>` 或缺少 `assetId` 的项丢弃。切项目按项目隔离，切回不复活已关闭页。

## 5. 行为规则

1. **页面栏**：项目栏下方渲染 `page-bar`；固定「工作台」页（`page-tab-workspace`，无关闭按钮）；文件页 `page-tab-file-{assetId}` 带关闭按钮 `page-tab-close-{assetId}`；页面较多时横向滚动，不换行挤压。
2. **打开文件页**：入口为资产详情 / 文件列表的「在页面中打开」（选择器 `asset-open-page`）；若该资产已有 `file:<assetId>` 页则激活并定位，否则新建页并调 `asset/read {assetId}` 取正文与摘要；`asset/read` 失败（非文本 / 缺失 / 超限 / 非 UTF-8）时页面显示内核中文错误与「关闭」入口，不回落直接读盘。
3. **文件页只读正文**：文件页正文用 `asset/read` 返回的 `content` 逐行渲染（复用 `doc_line_rows` 行号与截断提示，`DOC_BODY_MAX_LINES`）；不调用 `std::fs::read_to_string`。读取回包带 `assetId`，切页后迟到回包按 `assetId` 丢弃，不串到当前页。
4. **激活与关闭**：切页只改内存状态，不触发保存 / 执行 / 发送；关闭当前页返回最近使用的存活页（无其他页则回工作台）；关闭后台页不改变当前激活页（若关闭的是激活页按前述回退）；关闭未保存页（`dirty` 或内存草稿非空）先显示确认（`page-close-confirm`：继续编辑 / 放弃并关闭），首期文件页只读，确认路径用后续编辑页的假内核 / 状态测试覆盖。
5. **切项目隔离**：`active_project` 变化时页面栏切换到目标项目的页面集与 `activePage`；上一项目的页面、正文缓存与引用目标不显示；旧项目迟到 `asset/read` 回包按 `projectId` / `assetId` 丢弃；切项目不触发任何保存、执行或发送，也不发 `asset/save`。
6. **隐藏页与快捷键**：`Ctrl+S` 只作用于当前激活的 Markdown 文件页；隐藏页（非激活页）不响应；首期只读页收到 `Ctrl+S` 不产生 `asset/save` 调用（为后续编辑卡留出拦截点，见 `init_events.rs` 键盘拦截）。
7. **旧文档 tab 衔接**：会话区现有文档 tab 与 `open_doc_tab` 保留，不改其行为；资产页「在新 tab 打开」保留；新增页面栏入口独立，避免同卡改动两套 tab 语义。`render_doc_body` 是否改走 `asset/read` 由实现决定，但文件页不得直接读盘。
8. **持久化时机**：页面列表 / 活动页变化与 `persist_view_state` 一起写盘（无头测试由 `view_state_writable = false` 关闭）；写入失败只打 stderr，不影响界面。

## 6. 接口（RPC 消费，不改内核）

| 方法 | 入参 | 出参 | 视图用途 |
|---|---|---|---|
| `asset/read` | `{assetId}` | `{assetId, path, content, contentHash, updatedAt}` | 文件页读取正文与基准摘要 |
| `asset/get` | `{assetId}` | `{detail:{asset,refs,events}}` | 文件页元数据 / 侧栏（沿用） |
| `asset/list` | `{projectId?}` | 资产列表 | 资产页打开入口（沿用） |

本卡不调用 `asset/save` / `asset/update`。

## 7. 选择器契约（登记进 `ui/test_selectors.rs`）

固定名：`page-bar`、`page-tab-workspace`、`asset-open-page`、`page-file-body`、`page-close-confirm`、`page-close-confirm-discard`、`page-close-confirm-keep`。
动态键（`format!` 生成）：`page-tab-file-{assetId}`、`page-tab-close-{assetId}`、`page-file-error-{assetId}`。全部 kebab-case，禁用中文文案作键。

## 8. 测试用例清单（先清单、后自动化）

`view_state/tests.rs` 单测 + 场景 `crates/apiarist-view/tests/ui/scenarios/31-page-tabs-file.json` + 无头视图测试（走 `ui/tests_harness/`）。

| 编号 | 用例 | 断言要点 |
|---|---|---|
| T1 | v2 编解码往返 | `encode` 写 `version:2` 与 `pages`；`parse` 还原项目页面集、`activePage`、文件页元数据；旧字段（tabs/window/折叠/排序/游标）不丢 |
| T2 | v1 旧文件兼容恢复 | `{"version":1,"tabs":["a"],"window":…}` 解析成功，`pages` 为空、默认工作台；未知版本（如 3）与坏 JSON 仍返回 `None` |
| T3 | 页面集裁剪与默认 | `activePage` 不存在回落工作台；缺 `assetId` 的文件页被丢弃；`workspace` 缺失时补齐；重复页 id 去重 |
| T4 | 页面栏渲染与工作台固定 | 进入项目即显示 `page-bar` 与 `page-tab-workspace`，工作台无关闭按钮；打开资产后出现 `page-tab-file-{id}` |
| T5 | 文件页走 `asset/read` | 点 `asset-open-page` → `saw_call_with("asset/read", {assetId})`；正文来自假内核 `content`；不存在直接读盘（用假内核返回内容与磁盘不同验证） |
| T6 | 再次打开同一资产定位已有页 | 已开 `file:<id>` 时再次打开不新增页、只激活；不同资产 id 各自成页 |
| T7 | 关闭当前页回最近存活页 | 关闭激活的文件页后激活上一存活页；无存活页回工作台；关闭不触发任何写 RPC |
| T8 | 切页 / 切项目不触发保存发送 | 切页、切项目过程 `rpc_methods` 无 `asset/save` / `asset/update` / `session/prompt`；切项目后不显示上一项目页面与正文 |
| T9 | 读取失败与迟到回包 | 假内核返回「非文本资产不支持读取」→ `page-file-error-{id}` 可见且不读盘；切页后旧页迟到回包不覆盖当前页 |
| T10 | 隐藏页与 Ctrl+S | 文件页只读时按 `Ctrl+S` 不产生 `asset/save`；非激活页不响应保存快捷键 |
| T11 | 未保存关闭确认 | 构造 `dirty` 页（单测或假内核）关闭时先显示 `page-close-confirm`；「继续编辑」保留页，「放弃并关闭」关闭并回退 |
| T12 | 持久化写盘隔离 | `view_state_writable = false` 时无头测试不写真实数据目录；`persist_view_state` 组装的 v2 结构含当前项目页面集 |

## 9. 交付与文档同步

- 代码：`view_state` v2 类型 / 解析 / 编码与单测、页面状态类型、页面栏与文件页渲染动作、`asset/read` 接入、选择器契约、场景 31、无头测试。
- 文档：`ui-specification.md` §7.1 FR-SHELL-11 改【部分实现】（view-state v2 与页面栏已落，浏览器页暂缓）并写证据；FR-SHELL-13 现状补「文件页只读改走 `asset/read`；三视图与编辑待后续卡」；`development-guide.md` FR-SHELL-11 / FR-SHELL-13 证据列同步；ADR 0039 保持已接受，不重写；本卡状态改已执行并记录命令与结果。
- 命令与结果如实记录；未测项单列。

## 10. 门禁（按 AGENTS.md §1 与协作指南 §4）

```bash
cargo fmt --all -- --check
cargo clippy -p apiarist-view --all-targets -- -D warnings
cargo test -p apiarist-view --lib view_state
cargo test -p apiarist-view --lib page
cargo test -p apiarist-view --lib test_selector_contract
bash scripts/check_rs_lines.sh
python3 scripts/unwrap_scan.py --gate
bash scripts/ui_test_inventory.sh --gate
python scripts/check_docs.py
python scripts/test_check_docs.py
```

单卡只跑定向测试；批次末统一 `cargo test --workspace` 与 `python3 scripts/perf_gate.py --gate`。提交前 `git diff --cached --check`，只暂存本卡文件。

## 11. 执行记录（2026-12-22）

- 代码：`view_state` v2、`ui/types/pages.rs`（`PagePane`）、`ui/app/page_{actions,bar_render,file_render}.rs`、`ui/render.rs` 页面栏挂载与文件页正文替换、`ui/app/asset_render.rs` 的 `asset-open-page`、`ui/app/init_events.rs` 的 `Ctrl+S` 拦截、`ui/test_selectors.rs`、场景 `31-page-tabs-file.json`、无头用例 `ui/tests_page_tabs/`（T4–T12）；场景 `25-orch-visual-walkthrough.json` 点击 `task-answer-t4` 前补 `scroll_to`（页面栏占用高度后 t4 贴容器底）。
- 命令与结果：`cargo fmt --all -- --check` 通过；`cargo clippy -p apiarist-view --all-targets -- -D warnings` 通过；`cargo test -p apiarist-view --bin apiarist-view tests_page_tabs` 9 passed；`view_state::` 15 passed；`selector_contract` 6 passed；场景 `scenario_runner`（01–31）1 passed；`bash scripts/check_rs_lines.sh` 通过；`python scripts/unwrap_scan.py --gate` 通过；`bash scripts/ui_test_inventory.sh --gate` 通过（31 个场景 / 134 个 gpui 用例）。
- 未通过（基线既有，与本卡无关）：`python scripts/check_docs.py` 报 `integration index mismatch: docs/design/local-model-delegation-prompt.md`（主线同错）及本 worktree 缺被 `.gitignore` 忽略的 `docs/research/probes/2026-12-19-embedded-browser/README.md`；`python scripts/test_check_docs.py` 同因 1 项基线失败。

## 12. 后续卡（本卡完成后）

1. **Markdown 三视图与编辑（FR-SHELL-13）**：原文 / 分栏 / 预览、滚动联动、预览基于打开时快照、选段引用到会话草稿；消费 `asset/save` 冲突结果（保留草稿与差异、重新读取前提示替换影响）；「同步到编辑稿」只写编辑草稿不发布（编辑稿契约随 O23）。
2. **内置浏览器内容页（FR-SHELL-12）**：依赖 ADR 0036 探针 P1–P6（暂缓，待 Linux 环境）。
3. **草稿与页面跨重启**：如产品决定持久化页面标签与未保存草稿，另立草稿表契约（ADR 0039 D4 当前明确不跨重启）。
