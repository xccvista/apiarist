# 剩余 6 项任务：详细设计草案

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../../README.md)。

> 基线：`main` 工作区（2026-11-30 批次后）。schema `v15`（`state.rs:16`），`main.rs` 11,258 行。
> 范围：`implementation-task-list.md` 中 6 项 `BLOCKED`。这些任务不是「模型写不动」，而是缺**数据模型 / ADR / 实机环境**。
> 本文给到可直接拆片派发的粒度；每片都标注输入上下文与预期输出上限。

---

## 0. 通用约束（本地模型 256k 输入 / 32k 输出）

本地模型在接近上限时指令遵循与代码正确率明显下降，因此按以下硬约束派发：

| 约束 | 取值 | 说明 |
|---|---|---|
| 单次输入 | ≤ 120k tokens（约 300 KB 文本） | 留一半余量；`main.rs` 单文件约 450 KB，**禁止整文件投喂** |
| 单次输出 | ≤ 6k tokens（约 150–200 行） | 32k 是硬上限，不是目标；超过 200 行拆片 |
| 单次改动 | 1–2 个文件、1–3 个函数 | 每片必须能独立 `cargo check` |
| 上下文形态 | 文件头导入 + 目标函数全文 + 同类实现样例 | 不投喂无关页面 |
| 验收 | `cargo check --workspace` + 标记 + 语义检查 | 纯标记不够，见 §6 |

**为什么不能整文件**：`main.rs` 11,258 行，仅此一个文件就约 150k tokens，加上系统提示与契约会逼近 256k；模型会开始丢字段、漏初始化、编造方法。

### 0.1 统一任务卡模板

每次派发只给一个切片，格式固定：

```
唯一目标：<一句话>
现状证据：<file:line + 现有函数名>
接口契约：<RPC 名 / 参数 / 返回，均来自 endpoint.rs 实际实现>
改动边界：<允许编辑的函数名 / 禁止触碰的模块>
验收标记：<必须出现的字符串> + <必须不出现的写法>
相关代码：<导入 30 行 + 目标函数全文 + 1 个同类样例，截断处标注>
输出协议：<<<EDIT file ...>>> 块，禁止解释
```

---

## 1. 依赖关系与建议顺序

```
B11 变更集账本 ──> B15 逐目录确认
      │
      └──> （diff 面板复用 B11 数据）

B12 三挡授权 ──┐
B13 直接接管 ──┴──> 均需 ADR（不改数据模型即可先落 schema 列）

B14 工具生成/试跑 ──> 依赖 sandbox 执行机制（ADR 0012 仍 OPEN）
P2-9 IME/多窗口 ──> 实机验证为主，代码改动最小
```

建议顺序：**B11 → B15 → B12 → B13 → B14 → P2-9**。前三项可并行（不同文件），B14 需先裁定沙箱机制。

---

## 2. B11 diff 视图（FR-SESS-14 / V-02 / V-05）

### 2.1 现状

- 无变更集账本；`fs` 工具写入只记 `hash_before/hash_after`（`tools/fs.rs:83-161`），旧内容仅在覆盖时进回收区。
- 会话详情只有消息流与工具调用，无 diff。
- 日志一次性取 40 条（`main.rs` 会话渲染处 `.take(40)`），无增量订阅。

### 2.2 数据模型（migration v16，新增，不改旧表）

```sql
CREATE TABLE IF NOT EXISTS change_sets (
    id          TEXT PRIMARY KEY,
    project_id  TEXT,
    session_id  TEXT NOT NULL,
    task_id     TEXT,
    path        TEXT NOT NULL,          -- 绝对路径
    dir         TEXT NOT NULL,          -- 父目录，B15 按此聚合
    kind        TEXT NOT NULL CHECK(kind IN ('create','modify','delete')),
    hash_before TEXT,                   -- create 为 NULL
    hash_after  TEXT,                   -- delete 为 NULL
    before_text TEXT,                   -- 截断后保留，NULL 表示超限
    after_text  TEXT,
    bytes       INTEGER NOT NULL DEFAULT 0,
    truncated   INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_change_sets_session ON change_sets(session_id, created_at);
CREATE INDEX IF NOT EXISTS idx_change_sets_dir ON change_sets(session_id, dir);
```

约束：
- 单文件文本上限 **256 KB**；超限只存 hash 与 `truncated=1`，视图显示「文件过大，仅展示元数据」。
- 只记录 `fs` 工具的写入；`exec` 命令产生的副作用不由本账本覆盖（在 UI 明确标注）。
- 账本 append-only（加 `BEFORE UPDATE/DELETE` 触发器，与 `task_events` 同款，`state.rs:269-274`）。

### 2.3 写入捕获点

`tools/fs.rs` 写入函数（`write_file`，约 L70-165）：
1. L83 已 `read` 目标文件算 hash —— 复用这份字节作为 `before_text`，不要二次读盘。
2. 写成功后、`commit_write_intent` 前后，调用 `store.record_change_set(...)`。
3. `kind` 判定：`hash_before=None` → `create`；否则 `modify`。删除工具单独接入时记 `delete`。
4. 失败路径（L152-156）**不记账**。

### 2.4 RPC（`endpoint.rs` 新增 4 个）

| 方法 | 参数 | 返回 |
|---|---|---|
| `changeset/list` | `{sessionId, dir?, limit?=100, before?}` | `{changes:[{id,path,dir,kind,additions,deletions,truncated,createdAt}], nextCursor}` |
| `changeset/get` | `{changeId}` | `{change:{...,beforeText,afterText,truncated}}` |
| `changeset/summary` | `{sessionId}` | `{dirs:[{dir,files,additions,deletions,state}], total}` |
| `changeset/review` | `{sessionId, dir, decision:"approved"\|"rejected"}` | `{ok, state}`（B15 用） |

`additions/deletions` 在写入时算好存列（避免列表时解析全文）；diff 文本在 `changeset/get` 时由前后文本生成（统一 diff，纯函数 `diff::unified`）。

### 2.5 视图

会话详情增加页签：**消息 | 改动 | 日志**。
- 「改动」：按 `dir` 分组，组头显示 `+N/-M` 与确认状态；展开某文件时调 `changeset/get`，渲染等宽 diff（`+` 绿 / `-` 红 / 上下文灰）。
- 分页：默认 100 条，滚动到底加载 `before` 游标；**不整文件渲染**。
- 订阅：写入成功后内核发 `changeset.updated`（`client_events`），视图用 `events/since` 增量刷新（复用 P2-6 机制）。
- 空态：「本会话尚无文件改动；`exec` 命令的副作用不计入」。

### 2.6 分片派发

| 片 | 内容 | 上下文（估算） | 预期输出 |
|---|---|---|---|
| B11-1 | migration v16 + `record_change_set` / `list` / `get` + 单测 | `state.rs` 头部 120 行 + 写入样例 80 行 ≈ 25k | ≤120 行 |
| B11-2 | `fs.rs` 捕获（复用 before 字节） | `fs.rs` L60-170 ≈ 15k | ≤60 行 |
| B11-3 | 4 个 RPC + `diff::unified` 纯函数 | `endpoint.rs` 片段 200 行 ≈ 30k | ≤150 行 |
| B11-4 | 页签 + 目录分组列表 | `render_session` 头部 + 字段块 ≈ 35k | ≤180 行 |
| B11-5 | diff 面板 + 游标分页 + 事件刷新 | B11-4 产物 + 事件样例 ≈ 30k | ≤150 行 |

---

## 3. B15 改动逐目录确认（FR-SESS-25）

### 3.1 设计

在 B11 账本上增加确认表：

```sql
CREATE TABLE IF NOT EXISTS change_reviews (
    session_id TEXT NOT NULL,
    dir        TEXT NOT NULL,
    state      TEXT NOT NULL CHECK(state IN ('pending','approved','rejected')),
    decided_at INTEGER,
    PRIMARY KEY(session_id, dir)
);
```

- 首次出现某目录的改动时插入 `pending`。
- `changeset/review` 更新状态并写 audit（`action=change.review`）。
- **结束会话守卫**：`session/close` 前检查 `pending` 目录；有则拒绝并回显目录清单（`session/close` 增加可选 `force=true`，但要二次确认）。
- 视图：会话头显示「N 个目录待确认」，点击跳到「改动」页签；目录组头提供「确认本目录 / 驳回」。

### 3.2 分片

| 片 | 内容 | 上下文 | 输出 |
|---|---|---|---|
| B15-1 | `change_reviews` DDL + review/summary 合并 | `state.rs` 片段 ≈ 20k | ≤100 行 |
| B15-2 | `session/close` 守卫 | `endpoint.rs` close 段 ≈ 10k | ≤50 行 |
| B15-3 | 目录组头按钮与状态徽标 | B11-4 产物 ≈ 25k | ≤100 行 |

---

## 4. B12 三挡授权模式（UF-2.3 / FR-SESS-17）

### 4.1 必须先裁定的 ADR

| 模式 | 语义 | 默认 |
|---|---|---|
| `confirm` | 每次 fs/exec/mcp 都询问，忽略已记忆授权 | 否 |
| `memory` | 命中 `permission_grants` 自动放行，未命中询问（**当前行为**） | 是 |
| `auto` | 仅对白名单动作自动放行（工作目录内 fs 写、只读 exec、只读 mcp），破坏性动作仍询问 | 否 |

`auto` 必须定义白名单与审计字段，否则不能实现。

### 4.2 数据与内核

```sql
ALTER TABLE sessions ADD COLUMN auth_mode TEXT NOT NULL DEFAULT 'memory'
    CHECK(auth_mode IN ('confirm','memory','auto'));
```

- `permission.rs::Broker::ask` 入口按模式分流：
  - `confirm`：跳过 `covers/remembered`（`permission.rs:375-393`），直接产生请求。
  - `memory`：保持现状。
  - `auto`：调用 `auto_allowed(session, need)`；放行时写 `permission.auto_allowed` 审计（带路径/命令摘要），并**不**写 grant。
- 模式变更写 audit `session.auth_mode`，并立即生效（Broker 每次从 store 读或短 TTL 缓存）。

### 4.3 RPC 与视图

- `session/auth_mode` `{sessionId, mode?}`：`mode` 缺省为读；写返回新值。
- `session/profile`/`session/get` 返回 `authMode`。
- 视图：会话头三段控件「确认 / 记忆 / 自动」，旁边「?」说明三挡差异（FR-SESS-17）；切换即调用，失败回滚显示。

### 4.4 分片

| 片 | 内容 | 上下文 | 输出 |
|---|---|---|---|
| B12-1 | migration + store 读写 + `auto_allowed` 纯函数 + 单测 | `permission.rs` L1-140、L360-400 ≈ 30k | ≤150 行 |
| B12-2 | `Broker::ask` 分流 + 审计 | `permission.rs` `ask` 全文 ≈ 25k | ≤120 行 |
| B12-3 | `session/auth_mode` RPC | `endpoint.rs` session 段 ≈ 15k | ≤60 行 |
| B12-4 | 三段控件 + 说明 | 会话头渲染 ≈ 30k | ≤120 行 |

---

## 5. B13 「直接接管」动作（UF-2.4）

### 5.1 设计

不改 `scopes.status` 的 CHECK（SQLite 不能就地改），新增控制列：

```sql
ALTER TABLE scopes ADD COLUMN control_mode TEXT NOT NULL DEFAULT 'auto'
    CHECK(control_mode IN ('auto','human'));
```

- `orchestration/scope/takeover {scopeId}`：`control_mode='human'`、`status='paused'`、写 `scope.takeover` 审计；调度器遇到 `human` **不再派发**新 task。
- `orchestration/scope/release {scopeId}`：`control_mode='auto'`、`status='running'`、写 `scope.released`。
- 已在跑的 task 不强制杀；视图提示「接管后新任务不再派发，运行中任务可单独终止」。
- `orchestration/scope/list` 返回 `controlMode`。

### 5.2 视图

链路页/编排页顶部接管条：「自动执行中 · 直接接管」↔「人工接管中 · 交还自动」。接管期间显示黄色横幅与「恢复自动」按钮。

### 5.3 分片

| 片 | 内容 | 上下文 | 输出 |
|---|---|---|---|
| B13-1 | migration + `set_control_mode` + 调度守卫 + 单测 | `state.rs` scopes 段、`worker.rs` 调度入口 ≈ 30k | ≤120 行 |
| B13-2 | takeover/release RPC + list 字段 | `endpoint.rs` L432-490 ≈ 15k | ≤70 行 |
| B13-3 | 接管条 UI | 编排页头部 ≈ 25k | ≤100 行 |

---

## 6. B14 检查工具生成 / 沙箱试跑 / 批准流（FR-IND-27~29）

### 6.1 现状

- 行业包契约已有 `toolgen` 组（`industry.rs:24`），但无生成、试跑、批准流程。
- `sandbox.rs` 只做预检，`active` 恒为 `false`（`sandbox.rs:54-58`），不能直接当隔离用。

### 6.2 设计

1. **生成**：`toolgen` 条目结构（写进 pack draft 的 `toolgen` 数组）：
   ```json
   {"id":"lint-api","name":"API 规范检查","command":"node","args":["tool.js"],
    "inputs":["repo"],"timeoutMs":30000,"network":false,"produces":"exit_code"}
   ```
   `industry/toolgen/preview {packId}` 只做校验与展示，不落库。
2. **试跑**：`industry/toolgen/trial {packId, toolId, input}`：
   - 仅当 `bwrap` 可用时执行；不可用直接返回 `{ok:false, reason:"沙箱不可用"}`，**不降级到宿主执行**。
   - 隔离参数：只读挂载工具目录、可写临时目录、`--unshare-net`、`--die-with-parent`、超时 30s、输出截断 64 KB、环境变量白名单。
   - 返回 `{exit, stdoutTail, stderrTail, durationMs, isolated:true, mechanism:"bubblewrap"}`。
3. **批准**：`industry/toolgen/submit {packId, toolId}` 写入 pack draft，并创建收件箱条目：
   - `kind='risk'`、`payload.type='checker_approval'`（不改 `inbox_items.kind` 的 CHECK）。
   - 批准 → `industry/publish` + `capability/register(kind='checker')`；驳回 → 保留草稿并记原因。
4. **审计**：生成、试跑、批准各一条 `checker.*` 审计，含命令摘要与退出码。

### 6.3 分片

| 片 | 内容 | 上下文 | 输出 |
|---|---|---|---|
| B14-1 | `toolgen` 校验/规范化 + 单测 | `industry.rs` L1-160 ≈ 25k | ≤120 行 |
| B14-2 | `sandbox::run()`（bwrap） | `sandbox.rs` 全文 104 行 + exec 样例 ≈ 20k | ≤130 行 |
| B14-3 | preview/trial/submit 三个 RPC | `endpoint.rs` industry 段 ≈ 20k | ≤120 行 |
| B14-4 | 行业页工具卡 + 试跑结果 + 批准入口 | 行业页渲染 ≈ 30k | ≤150 行 |

> B14 在 ADR 0012（沙箱机制）裁定前只做 B14-1/3 的非执行部分；B14-2 需先裁定。

---

## 7. P2-9 Ubuntu 26 中文 IME 与多窗口

### 7.1 IME（主风险）

代码侧已全部使用 `InputState / TextareaState`（`main.rs:48` 导入），IME 主要由 GPUI 平台层处理。风险点在**自定义按键拦截**：
- 命令面板 `intercept_keystrokes`（`main.rs` L570-690）会吞掉可打印字符；组合输入期间必须放行。
- 会话输入框、搜索框的 Enter 发送逻辑需在 `ime_composing` 时跳过。

设计：
1. 审计所有 `on_key_down / intercept_keystrokes`，新增统一的 `should_ignore_key(event)`：组合中、或 `key` 为空时返回 true。
2. 组合输入不做手动缓冲，交给平台 IME；只处理提交后的文本。
3. 实机矩阵：fcitx5（Wayland / X11）、ibus（Wayland）、中文标点、长按候选、Esc 取消组合。

### 7.2 多窗口（低优先级）

- 现状：单窗口 `gpui_kit::open_window`（`main.rs:11025-11031`）。
- 设计：新增「在新窗口打开改动/链路」命令，`open_window` 创建只读副窗，共享 `AppContext`，主窗仍是唯一写入方；副窗关闭不影响主状态。
- 若时间不足，先交付 IME 修复并把多窗口标记为后续。

### 7.3 分片

| 片 | 内容 | 验证 |
|---|---|---|
| P2-9-1 | 键事件守卫（组合/空键放行） | `cargo test` + 手工输入法用例 |
| P2-9-2 | 输入框 Enter 发送的组合态守卫 | 手工用例 |
| P2-9-3 | 副窗只读视图（可选） | 开/关副窗不丢状态 |

> 该项验收以**实机**为准，模型只能完成代码部分，不能替代 IME 环境测试。

---

## 8. 派发预算总表

| 任务 | 片数 | 单次最大输入 | 单次最大输出 | 可并行 |
|---|---|---|---|---|
| B11 | 5 | 35k | 180 行 | B11-1/2/3 顺序；4/5 依赖 3 |
| B15 | 3 | 25k | 100 行 | 依赖 B11 |
| B12 | 4 | 30k | 150 行 | 1→2→3→4 |
| B13 | 3 | 30k | 120 行 | 1→2→3 |
| B14 | 4 | 30k | 150 行 | 1/3 先行；2 待 ADR |
| P2-9 | 3 | 20k | 100 行 | 手工验证为主 |

**总调用数约 22 次**，而不是 6 次。每次只带目标函数与同类样例，避免 256k 上限导致的退化。

---

## 9. 验收与门禁补强

本轮批次暴露的门禁盲区，剩余任务必须补上：

1. **多标记**：每片要求 ≥2 个语义标记（如 B11-4 必须同时出现 `changeset/list` 与 `render_changes`）。
2. **反标记**：禁止 `Option<String>` 冒充多选、禁止 `Box::leak`、禁止 `cx.entity()`、禁止调用不存在的 RPC。
3. **最小编辑块**：多段任务 ≥3 块，否则判为输出不完整并重试。
4. **未使用变量检查**：`cargo check` 的 `unused variable` 视为失败——本轮 A5/B10/A18 都是「构建了节点但没挂载」。
5. **语义抽检**：每片应用后人工/脚本检查入口是否可达（按钮是否在 render 树里），不只看字符串。

---

## 10. 待裁定事项（ADR）

| 编号 | 事项 | 影响任务 |
|---|---|---|
| ADR-A | 三挡授权 `auto` 的白名单与审计字段 | B12 |
| ADR-B | 变更集是否覆盖 `exec` 副作用；确认驳回后的语义（阻断写入还是仅标记） | B11 / B15 |
| ADR-C | 沙箱机制与默认档位（ADR 0012 现为 OPEN） | B14 |
| ADR-D | 接管期间运行中任务的处置（继续 / 暂停 / 终止） | B13 |
| ADR-E | 多窗口是否共享同一 `AppContext` 写权限 | P2-9 |

裁定前可先落的无争议部分：B11-1、B12-1、B13-1、B14-1、P2-9-1。

---

## 11. 裁定结果与拆片修订（2026-12-01）

用户已裁定以下事项，实施以本节为准：

| 编号 | 裁定 |
|---|---|
| ADR-A（B12） | `auto` **仅**自动放行工作目录内的 fs 写，并写 `permission.auto_allowed` 审计；exec / env / mcp 一律询问，且 auto 不读取已记忆授权。`confirm` 连工作目录内也询问。`memory` 保持现状。 |
| ADR-B（B11/B15） | 变更账本只覆盖 `fs` 工具的写；`exec` 产生的副作用不覆盖，界面明确标注。目录被驳回只改确认状态，不撤销已写入文件；未确认目录由 `session/close` 守卫拦截。 |
| ADR-C（B14） | 优先 bwrap 隔离；bwrap 不可用时**不得静默降级**，仅当调用方显式 `confirmHost=true` 才允许宿主执行，并写审计。 |
| ADR-D（B13） | 接管时同时暂停运行中任务（复用 `pause_scope_tasks`），交还时恢复（`resume_scope_tasks`）。 |
| ADR-E（P2-9） | 本期只交付 IME 键事件守卫与空文本发送守卫；多窗口留待后续，不在本批实现。 |

拆片修订（编号以 `scripts/impl-orchestrator.py` 的 batch C 为准）：

| 任务 | 片数 | 说明 |
|---|---|---|
| B11 | 7 | B11-0 diff 纯函数；B11-1 v16 DDL；B11-2 store；B11-3 fs 捕获；B11-4 RPC；B11-5 列表页签；B11-6 diff 面板；B11-7 日志与分页 |
| B15 | 3 | B15-1 review store；B15-2 review RPC + close 守卫；B15-3 目录按钮 |
| B12 | 4 | v17 + store；门控分流；RPC；三挡控件 |
| B13 | 4 | v18 + store；调度守卫；takeover/release RPC；接管条 UI |
| B14 | 5 | 校验；set_toolgen；sandbox::run；三个 RPC；行业页工具页签 |
| P2-9 | 2 | 键事件守卫；空文本发送守卫 |
