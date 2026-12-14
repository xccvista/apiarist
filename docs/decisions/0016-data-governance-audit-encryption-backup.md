# ADR 0016 · 数据治理：审计策略、加密边界、备份生命周期与 v5 表批次

日期：2026-11-25 · 状态：`USER` 裁定（采纳 [R3](../../research/open-items/R3-kernel-data-contract.md) §8 的建议，U20）

## 1. 背景

[R3 待办项调研](../../research/open-items/R3-kernel-data-contract.md#8-待办项调研2026-11-25) 收敛了四项：审计保留与体积、静态加密范围、WAL 调优、备份生命周期；同时明确了 v5 表批次。用户裁定「全部采纳」。

实测依据：审计 ~390–486 B/行（50 万行 185 MB）；50 万行时最近事件查询 0.3 ms、近 7 天计数 16 ms；应用自建目录 `775`、库 `644`（`umask 022`）；`audit_events` 当前无任何写入方。

## 2. 裁定

### D1 审计策略：只追加，不设保留期

- 审计**不按时间删除**，保留期仅适用于回收区与资产（`FR-GOV-13`）。
- 体积阈值：**256 MB 提醒导出、1 GB 强提醒**；阈值入 `settings`，不写死。
- 导出格式：`JSONL.gz`，包含条数、首尾 `id/at` 与内容 hash 链；导出必须可回读校验。
- 导出**不删除**库内记录；「导出后截断」需要另立 ADR 修改 `FR-GOV-13`，当前不做。
- 审计写入前脱敏：不记密钥、令牌、完整环境变量（`FR-GOV-14`）。

### D2 加密边界：不引入应用层加密

- 凭证继续只存系统 keyring，库内仅 `api_key_ref`；keyring 不可用时**报错而非明文回退**。
- 数据目录 `0700`；库、WAL/SHM、备份文件 `0600`（创建后显式设置，不依赖 `umask`）。
- 依赖 OS 全盘加密作为静态加密边界；不做 SQLCipher、不做字段级加密。
- 备份 / 导出的便携加密（如 `age` 口令）后置，不进本轮。
- 日志与审计统一走脱敏函数；审计详情禁止写入 `get_env` 值、`Authorization`、完整命令。

### D3 备份生命周期

- 迁移前备份保留**同旧版本最近 2 份**，更早的按文件名解析删除；成功打开库后再清理，失败不动备份。
- 备份创建后立即 `0600`；命名维持 `apiarist-backup-v<旧版本>-<时间戳>.db`。
- 恢复流程后置为 `apiarist db backup` / `apiarist db restore`（停内核 → 替换 → 校验 `schema_version` / `schema_migrations` / 行数）；库备份不含工作区文件。

### D4 v5 表批次

| 批次 | 表 |
|---|---|
| **v5（本轮）** | `settings`、`specs`、`spec_revisions`、`spec_requirements`、`requirement_links` |
| v6 | `assets`、`asset_signals`（字段与数值待 U17 后续裁定） |
| 待 ADR | `knowledge_sources` / `knowledge_snapshots`；`scopes` / `tasks` / `task_events` / `chain_events` / outbox |

- `requirement_links.kind` 与 `.segment` 用 `CHECK` 枚举（R11 建议 2）；不做第二套任务状态。
- `settings` 存放审计体积阈值、备份保留份数、授权记忆开关等可调项。
- **顺序**：先接审计写入，再扩表；否则体积观测与仪表盘无数据。

### D5 审计写入契约（本轮实现）

| 动作 | `action` | 关键字段 |
|---|---|---|
| 写文件（新建 / 覆盖） | `write` | 路径、`hash_before`（新建为空）、`hash_after`、批准方式、字节数 |
| 覆盖快照入回收区 | `overwrite_snapshot` | 原路径、快照路径、旧 hash |
| 脚本执行 | `exec` | 命令 **sha256 + 长度**（不存原文）、批准方式、退出码 |
| 读环境变量 | `env_read` | 变量名（不存值）、批准方式 |
| MCP 工具调用 | `mcp_call` | server、tool、参数 sha256、批准方式 |
| 拒绝 | `denied` | 上述动作对应字段 + 拒绝原因 |

- `approval` 枚举：`auto`（工作目录内 / 已记忆）、`allow_once`、`allow_session`、`denied`。
- 审计写入为**尽力而为**：失败不阻断工具执行，但必须 `eprintln` 并在后续接入 `notice`；文件系统与数据库无法原子提交，靠前后 hash 关联追溯。
- 覆盖保护已有的回收区快照与 `write_intents` 字段保持现状，不因本轮改语义。

## 3. 后果

- 库体积单调增长，1 GB 后必须导出；不做自动截断，审计可信度优先。
- 无应用层加密：数据文件被同用户进程读取的风险仍在，靠权限与磁盘加密兜底。
- 备份最多 3 份（当前 + 2 份旧版本），磁盘占用可预测。
- v5 迁移一次性新增 5 张表；`assets` 等留待字段定稿，避免二次改列。

## 4. 开放项

- 审计导出的 UI / CLI 入口与保留策略的最终交互。
- `age` 便携加密、`apiarist db backup/restore` 命令。
- `assets` / `asset_signals` 字段与 U17 数值。
- 审计写入失败时的用户可见提示（`notice` 接入）。
- 编排事件表落地后的 WAL 观测项（写延迟 p95、WAL 峰值、库增长）。
