# R11：需求链路 schema（内核外键与事件模型）

日期：2026-11-25 · 状态：**已裁定**（[ADR 0014](../../decisions/0014-product-semantics-baseline.md)，U18）；Spec 存储待定 · 关联：[PLAN](PLAN.md) · [需求文档](../../requirements/apiarist-requirements.md) §8.11 / §9 · [R3](R3-kernel-data-contract.md) · OPEN-09

## 1. 问题

需求链路的 8 段（意图 / 计划 / 执行 / 证据 / 授权 / 改动 / 资产 / 追溯）如何由内核外键提供，视图不自建关联表；事件模型怎么设计才不变成「第二套任务状态库」。

## 2. 现有事实（`FACT` / `DESIGN`）

| 项 | 现状 | 位置 |
|---|---|---|
| 8 段映射 | 意图 → Spec；计划 → 会话 plan / Spec 任务；执行 → 工具消息 / 编排；证据 → `run_script` 结果；授权 → 收件箱；改动 → 会话 changes；资产 → 项目资产；追溯 → 审计 | 需求 §8.11.2 |
| 硬约束 | 映射必须由内核外键提供，视图不得自建关联表 | FR-IND-35 |
| 非目标 | Spec 不是第二套任务状态库 | 需求 §1.4 |
| 状态判定 | 各段 done / warn 由数据推导，不预置占位 | FR-IND-34 |
| 现有表 | 只有 `sessions` / `messages` / `model_endpoints`；无 Spec / 编排 / 资产 / 审计表 | `state.rs:85-113`（旧稿；[模块入口](../../../crates/apiarist-core/src/state/mod.rs)） |
| R3 草案 | 已列 `requirement_links(req_id, task_id, receipt_id)`，字段未定稿 | [R3](R3-kernel-data-contract.md) §3 |

## 3. 设计约束

1. 链路是**投影**，不是新的事实源：会话、消息、审计、资产、编排任务各自已有权威表，链路只引用。
2. 事件只追加；投影可重建；不得出现「链路表说完成、任务表说运行中」的双写冲突。
3. Spec 文本与链路状态分开：Spec 可编辑并可产生新修订，链路记录「基于哪个修订」。
4. 不新增任务状态机；任务状态仍由 `tasks` 表权威（需求 §10.5）。

## 4. 表草案（`DESIGN`）

### 4.1 主数据

```
specs(
  id           TEXT PK,
  project_id   TEXT NOT NULL,
  name         TEXT NOT NULL,
  status       TEXT NOT NULL,        -- draft / active / archived
  created_at   INTEGER NOT NULL
)

spec_revisions(
  id           TEXT PK,
  spec_id      TEXT NOT NULL REFERENCES specs(id),
  rev          INTEGER NOT NULL,
  source_path  TEXT,                 -- 源文档位置
  content_hash TEXT NOT NULL,
  created_at   INTEGER NOT NULL,
  UNIQUE(spec_id, rev)
)

spec_requirements(
  id           TEXT PK,              -- req_id，链路主键
  spec_rev_id  TEXT NOT NULL REFERENCES spec_revisions(id),
  key          TEXT NOT NULL,        -- 需求条目键，如 REQ-01
  title        TEXT NOT NULL,
  acceptance   TEXT,                 -- 验收口径
  UNIQUE(spec_rev_id, key)
)
```

### 4.2 链路引用（一个 req 对多类对象）

```
requirement_links(
  id           INTEGER PK,
  req_id       TEXT NOT NULL REFERENCES spec_requirements(id),
  kind         TEXT NOT NULL,        -- session | message | task | audit | asset | inbox | checker
  ref_id       TEXT NOT NULL,        -- 对应表的 id
  segment      TEXT NOT NULL,        -- intent | plan | execute | evidence | govern | change | asset | trace
  created_at   INTEGER NOT NULL,
  UNIQUE(req_id, kind, ref_id)
)

evidence_records(
  id           TEXT PK,
  req_id       TEXT NOT NULL REFERENCES spec_requirements(id),
  kind         TEXT NOT NULL,        -- exit_code | test_stats | checker_verdict | diff_hash
  source_ref   TEXT NOT NULL,        -- tool call / audit id
  payload_json TEXT NOT NULL,
  verdict      TEXT,                 -- pass | fail | suspect
  created_at   INTEGER NOT NULL
)
```

### 4.3 事件（append-only）与投影

```
chain_events(
  seq          INTEGER PRIMARY KEY AUTOINCREMENT,
  project_id   TEXT NOT NULL,
  req_id       TEXT NOT NULL,
  segment      TEXT NOT NULL,
  action       TEXT NOT NULL,        -- linked | evidence_added | verdict | revision_changed
  payload_json TEXT NOT NULL,
  actor        TEXT NOT NULL,        -- user | agent | system
  at           INTEGER NOT NULL
)
```

- 投影表 `chain_segment_state(req_id, segment, status, updated_at, source_seq)` 由 `chain_events` 重放生成；**状态判定逻辑写在内核查询里**，不落布尔列。
- 视图只读投影 + 游标（`seq`），断线重连按游标补齐。
- 段的 done / warn 判定沿用需求 §8.11.2 的规则（例如 EXECUTE 有待补证据则 warn），判定函数是唯一实现，避免视图各算一套。

## 5. 写入路径

| 事件 | 谁写 | 事务 |
|---|---|---|
| 会话 / 消息创建 | 内核 | 与 `chain_events(execute)` 同事务 |
| 工具执行结果 / 证据 | 内核 | 与 `evidence_records` 同事务 |
| 收件箱批准 | 内核 | 与 `chain_events(govern)` 同事务 |
| 资产升级 / 归档 | 内核 | 与 `chain_events(asset)` 同事务 |
| Spec 编辑 / 发布修订 | 内核 | 与 `chain_events(revision_changed)` 同事务 |

- 单写者前提下可用单一事务；不得先写链路再异步补事实。
- 审计事件与链路事件可以是同一条记录的两个视图：`audit_events` 记安全语义，`chain_events` 记需求语义；二者通过 `source_ref` 互链，不复制敏感内容。

## 6. 判据

1. 任一段都能追到具体对象（会话 / 消息 / 任务 / 审计 / 资产），不是聚合数字。
2. 删除 / 归档对象后链路仍可解释（显示「已归档 / 已清除」而非断链）。
3. 投影可从事件重建，重建结果与在线状态一致。
4. 不产生第二套任务状态：任务状态查询直接走 `tasks`。

## 7. 建议

1. 采用「Spec 修订 + `requirement_links` 引用 + `chain_events` 投影」三层；不新建任务状态表。
2. `requirement_links.kind` 用枚举约束（SQLite `CHECK`），避免自由字符串。
3. 链路状态判定集中在内核一个函数；视图不重复实现。
4. 与 R3 一起建表；先落 `specs` / `spec_revisions` / `spec_requirements` / `requirement_links`，`chain_events` 在编排落地时再加。

## 8. 待定 / 需裁定

- Spec 的权威存储：文件（`requirements/design/tasks`）还是状态库；两者如何同步（ADR 0011 边界）。
- claim / unknown / RTM 缺口是否也进这套表，还是只做视图聚合。
- 需求条目删除 / 重命名后，历史链路如何保留（建议按 `spec_revision` 固定，不做跨版本自动迁移）。

## 9. 裁定结果（2026-11-25）

用户采纳第 7 节建议，写入 [ADR 0014](../../decisions/0014-product-semantics-baseline.md) D5：采用 Spec 修订 + `requirement_links` 引用 + append-only `chain_events` 投影；段状态由内核统一判定并可从事件重建；不建第二套任务状态。Spec 权威存储与 claim / unknown / RTM 归属仍待定。
