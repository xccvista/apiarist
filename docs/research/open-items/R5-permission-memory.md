# R5：授权记忆持久化调研

日期：2026-11-25 · 状态：**已裁定**（[ADR 0013](../../decisions/0013-asset-governance-baseline.md)，U17）；`revoke_session` 已实现、`permission_grants` 表已建；落库读写与 TTL 待接入 · 关联：[PLAN](PLAN.md) · [ADR 0006](../../decisions/0006-agent-tools-and-permission.md) · [security.md](../../security.md) §2 / §10

## 1. 问题

当前「本会话允许」只存在内核内存，重启即失效。是否需要落库、按什么键失效、TTL 多长、如何撤销、默认是否开启、有哪些威胁。

## 2. 现有事实（`FACT`，2026-11-25 读码）

| 项 | 现状 | 位置 |
|---|---|---|
| 存储位置 | `Broker.grants: Mutex<HashMap<session_id, Grants>>`，**纯进程内** | `permission.rs:95-98`（旧稿；[模块入口](../../../crates/apiarist-core/src/permission/mod.rs)） |
| 凭证类型 | `PathPrefix(Vec<PathBuf>)` / `exec: bool` / `env: bool` / `mcp: HashSet<(server, tool)>` | `permission.rs:81-87`（旧稿；[模块入口](../../../crates/apiarist-core/src/permission/mod.rs)） |
| 生效范围 | `covers()` 按会话判定；根路径不记忆 | `permission.rs:109-122`（旧稿；[模块入口](../../../crates/apiarist-core/src/permission/mod.rs)） |
| 根路径豁免 | 盘符根 / UNC 共享根不写入记忆前缀 | `permission.rs:248-258`（旧稿；[模块入口](../../../crates/apiarist-core/src/permission/mod.rs)） |
| 撤销 | 只有 `revoke_mcp(server)`，fs/exec/env 无撤销入口 | `permission.rs:126-131`（旧稿；[模块入口](../../../crates/apiarist-core/src/permission/mod.rs)） |
| 会话删除时清理 | **无**：`grants` 只增不减，随内核进程结束才消失 | 全局仅 18 处引用，无 remove |
| 生命周期 | `Broker` 在 `run_server` 创建，生命 = 内核进程 | `server.rs:77`（旧稿；[模块入口](../../../crates/apiarist-core/src/server/mod.rs)） |
| 超时 | 300s 未回复按拒绝 | `permission.rs:180-207`（旧稿；[模块入口](../../../crates/apiarist-core/src/permission/mod.rs)） |

> 两个直接结论：① 现状语义是「会话内有效、内核重启失效」，比「会话删除即失效」更宽——会话删了记忆还在，属于授权残留；② 没有任何查询 / 撤销 / 审计入口，用户看不到自己记过什么。

## 3. 威胁

| 威胁 | 说明 | 现有缓解 |
|---|---|---|
| 过期授权复用 | 落库后旧授权跨重启仍生效，用户以为已重置 | 无（现状靠进程重启兜底） |
| 会话 ID 复用 | 若会话标识可预测 / 复用，旧记忆套到新会话 | 无 |
| 路径被替换 | 前缀目录被改成符号链接 / 挂载点，授权越界 | 无（`covers_path` 只做字符串前缀） |
| 工具定义漂移 | MCP 工具签名变化后旧授权仍放行 | 有：`revoke_mcp`，ADR 0010 M4 |
| 授权残留 | 会话删除后记忆仍在，同 id 新会话继承 | 无 |
| 高危类别记忆过宽 | `exec` 一旦记住，同类命令全免问 | 设计如此（用户已知情） |

## 4. 候选方案

| 方案 | 做法 | 安全 | 体验 | 成本 |
|---|---|---|---|---|
| A 维持纯内存 | 现状，重启全清 | 最高 | 每次新内核重新问一遍 | 0 |
| B 落库 + 会话生命周期 | 写 `permission_grants`，会话删除级联清 | 高 | 视图重连 / 内核重启后不重复问 | 低 |
| C 落库 + 分类 TTL | 不同类别不同过期 | 中 | 好 | 中 |
| D 落库 + opt-in | 默认关闭跨重启，用户显式开启 | 高 | 可控 | 低-中 |

**建议 B 为基线 + D 作为跨重启开关**：默认「会话内有效」，落库只用于「会话恢复（R9）后免重复问」与「内核重启后同会话继续」；跨重启续用默认关闭，需用户显式开启。

## 5. 字段草案（`DESIGN`）

```
permission_grants(
  id            TEXT PK,
  session_id    TEXT NOT NULL,
  kind          TEXT NOT NULL,        -- fs | exec | env | mcp
  scope         TEXT,                 -- fs: 规范化路径前缀
  server        TEXT,                 -- mcp
  tool          TEXT,                 -- mcp
  created_at    INTEGER NOT NULL,
  expires_at    INTEGER,              -- NULL = 随会话
  revoked_at    INTEGER,
  source        TEXT,                 -- 对应 permission/request 的 requestId
  origin        TEXT NOT NULL         -- session | restore | optin
)
```

- 唯一键：`(session_id, kind, scope, server, tool)` 去重，重复批准只更新 `expires_at`。
- 失效规则：会话删除 → 级联删除；`origin=session` 且内核重启 → 保留（同一会话恢复）；`origin=optin` → 保留至 TTL。
- 撤销：单条 / 按会话 / 按类别 / 全部；撤销写审计事件。

## 6. 判据

1. 用户能看见「我记住过什么」并撤销。
2. 会话删除后不残留授权。
3. 内核重启不应静默扩大授权面（默认回到「重新询问」或同会话续用，二者需明确）。
4. 撤销与失效可审计。

## 7. 建议

1. **先补内存侧的会话清理**：`Broker` 增加 `revoke_session(session_id)`，会话删除时调用。这是当前就存在的缺陷，与是否落库无关。
2. **落库采用方案 B + D**：默认随会话，跨重启 opt-in；`permission_grants` 表随 R3 一起建。
3. **fs 授权前解析最终目标**：写入前对前缀目录做 `canonicalize`，防止符号链接换根；与 [security.md](../../security.md) §2 的复检要求一致。
4. 撤销入口进设置页（需求 §13），撤销动作写审计。

## 8. 待定 / 需裁定

- 默认是否允许跨内核重启续用（建议**否**，opt-in）。
- 分类 TTL 数值（exec 建议最短，fs 路径前缀中等，mcp 跟随工具 pin）。
- 是否把「授权记忆列表」做成独立视图，还是并入设置页。
- 前缀授权的失效条件：目录被移动 / 挂载点变化时是否自动撤销（需额外校验）。

## 9. 裁定结果（2026-11-25）

用户采纳第 7 节建议，写入 [ADR 0013](../../decisions/0013-asset-governance-baseline.md) D2：`permission_grants` 落库随会话；跨内核重启默认不续用（opt-in）；会话删除级联清理；`fs` 前缀授权前 `canonicalize`；先补 `revoke_session`。**分类 TTL 数值与是否独立授权列表视图仍待定**。
