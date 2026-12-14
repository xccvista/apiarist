> **历史资料 · 未采纳为接口契约**。字段名和方法仅属旧提案，不作为实现依据或待办。见[文档地图](../../README.md)。

1. 私有上下文从哪取：优先从 `orchestration/task/list` 返回的 task 对象中读取 `private_context`；若列表接口不返回完整上下文，则点击 task 后按 `task_id` 调 `orchestration/task/detail` 或 `orchestration/task/context` 补齐，并缓存到抽屉状态。
2. claim/verdict 字段叫什么：沿用 task 对象中的 `claim` 与 `verdict` 两个字段；展示时读取 `claim.status`、`claim.claimed_by`、`claim.claimed_at`，以及 `verdict.status`、`verdict.reason`、`verdict.checked_at`。若后端实际为 snake_case，则兼容 `claim_status` / `verdict_status`。
3. 产物在哪：产物从 task 对象的 `artifacts` 数组读取；每项展示 `name`、`path` 或 `url`、`size`、`created_at`。若 `artifacts` 缺失或为空，显示“无产物”。
4. 抽屉挂在哪一层：挂在 `render_orchestration` 返回的最外层编排区域根 `div` 内，作为最后一个 child；用 `.absolute().top_0().left_0().size_full()` 覆盖编排页，内部再放右侧或底部面板。点击 task 行打开，点击遮罩关闭。

需要的状态字段：
- `selected_task_id: Option<String>`
- `task_drawer_open: bool`
- `task_detail: Option<Value>`
- `task_detail_loading: bool`
- `task_detail_error: Option<String>`
- `task_list_cache: HashMap<String, Value>`

渲染层级：
- `render_orchestration`
  - 项目 chips
  - scope cards
  - task rows
  - 若 `task_drawer_open`：
    - 全屏遮罩
    - 抽屉面板
      - 私有上下文
      - claim
      - verdict
      - artifacts

风险点：
- `task/list` 可能只返回摘要，不含完整 `private_context`，需要 detail 接口兜底。
- 后端字段名可能不是 `private_context` / `claim` / `verdict` / `artifacts`，需要以真实 JSON 为准。
- 抽屉使用 `absolute` 覆盖时，父容器必须有明确尺寸，否则遮罩范围可能异常。
- task 行点击与遮罩关闭事件需要避免冒泡冲突。
- 大上下文或大量产物需要截断/滚动，避免渲染卡顿。
---

## 落地结论（2026-12-02，未改码）

核对真实代码后，这个「抽屉」**不需要再做**：

1. 任务行早就有「▸ 证据」展开（`main.rs` 里 `orch_evidence_open` + `task-evidence-toggle-*`），展开后直接渲染
   `claim` / `evidence` / `verdict` / `artifacts` 四项，verdict 还带状态色。
2. 真实字段名已确认：`TaskRow { id, scope_id, project_id, epoch, title, model, status, lease_until,
   budget_remaining_ms, watchdog, claim, evidence, verdict, artifacts, parent_session_id, created_at, updated_at }`
   —— 本方案第 2、3 点猜的字段名基本正确，但**没有 `private_context` 字段**，第 1 点无数据源。
3. 结论：如果将来要「抽屉」形态，只是把现有内联展开搬到侧边面板，属纯视觉重排；先把
   `private_context` 落到任务表，抽屉才有信息增量。
