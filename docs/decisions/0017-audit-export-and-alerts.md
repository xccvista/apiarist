# ADR 0017 · 审计导出与容量告警

日期：2026-11-25 · 状态：`USER` 裁定（采纳 [R15](../research/open-items/R15-audit-export-and-alerts.md) 建议，U21）

## 1. 背景

[ADR 0016](0016-data-governance-audit-encryption-backup.md) D1 已定「审计只追加、不设保留期、256 MB 提醒 / 1 GB 强提醒、可回读导出」，但未定链计算位置、压缩、导出入口与告警通道。R15 完成调研：现状 `audit_events` 无 hash 链列、通知通道只有 `session/update` 与 `permission/*`、`flate2` 仅传递依赖；1 GB ≈ 210–250 万行。

## 2. 裁定

### D1 hash 链在导出时计算

- 按 `(at, id)` 稳定排序；`row_hash = sha256(prev_hash || '\n' || 本行 JSONL 原始字节)`，首行 `prev_hash` 为空串。
- 链与 manifest 一起产出；验证端只读导出包即可重算。
- **不**给 `audit_events` 加 `prev_hash` / `row_hash` 列（v6 落库链留待完整性仪表需求）。
- 边界如实登记：导出链只能发现**导出包**被改，不能证明库内未被改；库内完整性依赖只追加触发器与文件权限。

### D2 压缩与产物

- 直接依赖 `flate2`（1.1.11，rust backend），流式 gzip，不整文件进内存。
- 产物：`audit-<起始at>-<结束at>-<导出时间>.jsonl.gz` + 同名 `.manifest.json`。
- manifest 字段：`schemaVersion`、`exportedAt`、`rowCount`、`first{id,at}`、`last{id,at}`、`chainHead`、`chainTail`、`fileSha256`（压缩后）、`filter`。
- 导出文件 `0600`；目录沿用数据目录 `0700`。

### D3 导出入口：内核 RPC + CLI

- 内核新增 `audit/export`：使用**只读第二连接**（WAL 并发读）分页读取，逐批 gzip 写盘；上界取开始时 `MAX(id)`，之后的新事件留给下次。
- CLI：
  - `apiarist audit status`：行数、库体积、阈值状态、最近导出水位。
  - `apiarist audit export --out <path> [--since-id N] [--since-time RFC3339]`。
  - `apiarist audit verify <file.jsonl.gz>`：重算行数、链、压缩摘要。
- UI 本轮只预留状态展示，「导出」按钮后置；不新增第二条导出实现。

### D4 告警：状态栏 + CLI，不阻断

- 阈值存 `settings`：`audit.size_warn_bytes=268435456`、`audit.size_alert_bytes=1073741824`。
- 检测点：库打开时一次 + 每 100 次追加后一次 `metadata.len()`；`audit_meta` 类事件不触发检测，避免自激。
- 跨阈值时：写一条 `audit_meta` 事件 + 推送新通知 `audit/alert`（`level`、`dbBytes`、`threshold`、`message`）；视图状态栏展示，CLI `audit status` 同步。
- 24h 去重（`settings` 存 `audit.last_warn_at` / `audit.last_alert_at`）；**不弹模态、不阻断**会话与写入。

### D5 导出水位

- 成功导出后写 `settings`：`audit.last_export_at` / `audit.last_export_id` / `audit.last_export_path`。
- 默认全量，`--since-id` / `--since-time` 支持增量；**不删除**库内记录（ADR 0016 D1）。
- `audit status` 显示「距上次导出新增 N 行」。

### D6 验收

- 5 万行导出 + `verify` 通过；手改一行、删一行、改 manifest 计数均报错。
- 导出期间并发写入无 `database is locked`，写入 p95 无明显退化。
- 阈值调小到 1 MB 可触发一次告警、24h 内不重复；`audit status` 数值正确。
- 导出文件 `0600`；内容不含命令原文、环境变量值、MCP 参数原文。

## 3. 后果

- 新增 `flate2` 直接依赖（已实测经 rsproxy 2.2s 构建；离线解析需先有索引缓存）。
- 内核多一个只读连接；导出与写入可并发，但导出本身占用磁盘 IO。
- 告警最多滞后 100 条事件；对桌面量级可接受。
- 库内篡改检测仍缺失，v6 若落库链需回填全量历史。

## 4. 开放项

- UI 的「导出 / 查看告警」入口与文案。
- 是否在 v6 增加落库链（`prev_hash` / `row_hash`）与校验命令。
- 增量导出是否成为默认（当前默认全量）。
- 编排事件表落地后的 WAL / 库体积观测项（R3 §8.3）。
