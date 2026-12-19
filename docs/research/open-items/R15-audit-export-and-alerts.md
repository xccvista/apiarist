# R15 · 审计导出与容量告警调研

日期：2026-11-25 · 状态：已采纳（[ADR 0017](../../decisions/0017-audit-export-and-alerts.md)，U21） · 关联：[ADR 0016](../../decisions/0016-data-governance-audit-encryption-backup.md) D1 · [R3](R3-kernel-data-contract.md) §8.1 · [PLAN](PLAN.md)

## 1. 问题

ADR 0016 已定「审计只追加、不设保留期、256 MB 提醒 / 1 GB 强提醒、导出 JSONL.gz 可回读」，但没有回答：谁检测体积、怎么导出、hash 链在哪算、告警走什么通道、导出后是否留水位。本文只调研，不改代码。

## 2. 现状事实

- 表结构（`state.rs:120-138`（旧稿；[模块入口](../../../crates/apiarist-core/src/state/mod.rs)））：

  ```sql
  audit_events(id TEXT PK, at INTEGER, session_id TEXT, action TEXT,
               path TEXT, approval TEXT, hash_before TEXT, hash_after TEXT, detail_json TEXT)
  ```

  只有 `(at)` 与 `(session_id, at)` 索引；触发器拒绝 `UPDATE` / `DELETE`；**没有 prev_hash / row_hash 列**。
- 写入唯一入口 `Store::append_audit_event` L346-L363`（旧稿；[模块入口](../../../crates/apiarist-core/src/state/mod.rs)），持单连接 `Mutex`；`detail_json` 已脱敏（命令只存 hash + 长度、env 只存名、MCP 参数只存 sha256）。
- 通知通道：视图只处理 `session/update`、`permission/request`、`permission/resolved`（[main.rs:395-435](/crates/apiarist-view/src/main.rs#L395-L435)）；**没有通用 notice / alert 方法**。
- CLI 是 clap 子命令（[main.rs:133-139](/crates/apiarist-cli/src/main.rs#L133-L139)），所有命令经 `Client::connect()` 连内核。
- 依赖：`sha2` 已是直接依赖；`flate2` 只在 lock 中（传递依赖），**未直接引入**。
- 实测体积：~410 B/行（常规）、~486 B/行（50 万行）；50 万行约 185 MB，即 **1 GB ≈ 210–250 万行**。

## 3. 关键设计选择

### 3.1 hash 链：导出时计算 vs 落库时计算

| 方案 | 做法 | 优点 | 缺点 |
|---|---|---|---|
| A 导出时链（**推荐**） | 按 `(at, id)` 稳定排序，逐行对「上一行 hash + 本行 JSON 字节」做 sha256，写入 manifest | 零迁移；格式自包含；验证只看导出包 | 只能发现**导出包**被篡改，库内篡改需重新导出才发现 |
| B 落库时链（v6 列） | 表加 `prev_hash`/`row_hash`，写入时计算 | 可随时校验库内完整性；能定位被改行 | 需 v6 迁移 + 全量回填；写入多一次 hash 与读上一行 |

推荐 A：ADR 0016 的诉求是「导出可回读」，B 属于额外完整性能力，等有审计仪表需求再上。链的对象是**导出行字节**（JSONL 原文），验证端重算即可，不依赖序列化库的字段顺序。

### 3.2 压缩与文件形态

- 选 `flate2`（`rust_backend`，无 C 依赖），`GzEncoder` 流式写，避免 1 GB 全读内存。
- 产物：`audit-<起始at>-<结束at>-<导出时间>.jsonl.gz` + 同名 `.manifest.json`：
  - `schemaVersion`、`exportedAt`、`rowCount`、`first{id,at}`、`last{id,at}`、`chainHead`、`chainTail`、`fileSha256`（压缩后）、`filter`。
- 文件权限 `0600`；目录沿用数据目录 `0700`。

### 3.3 导出路径：内核 RPC vs 离线直连

| 方案 | 做法 | 优点 | 缺点 |
|---|---|---|---|
| 内核 RPC（**推荐**） | 新增 `audit/export`，内核用**只读第二连接**分页读（WAL 允许并发读），逐批 gzip 写盘 | 不阻塞写入；CLI/UI 共用；路径统一 | 需处理导出期间的新行（以导出一刻的 `max(id)` 为上界） |
| 离线直连 | CLI 在内核停止时直接开库 | 简单 | 用户需先停内核；UI 无法用 |

推荐内核 RPC：导出上界取开始时 `MAX(id)`，之后新写入的事件留给下次；只读连接避免持写锁。
CLI 形态：

```
apiarist audit status                 # 行数、库体积、阈值状态、最近导出
apiarist audit export --out <path> [--since-id N] [--since-time RFC3339]
apiarist audit verify <file.jsonl.gz> # 重算行数/链/压缩摘要
```

### 3.4 告警检测与通道

- 阈值放 `settings`：`audit.size_warn_bytes=268435456`、`audit.size_alert_bytes=1073741824`（ADR 0016 D1），不写死。
- 检测点：库打开时一次 + 每 **100 次** `append_audit_event` 后查一次 `metadata.len()`（`stat` 级开销）；跨过阈值时写一条 `audit_meta` 事件（注意避免自激：`audit_meta` 写入不触发检测）并推通知。
- 通道：新增 `audit/alert` 通知（`level: warn|alert`、`dbBytes`、`threshold`、`message`），视图在状态栏显示；CLI `audit status` 同时可见。**不用模态弹窗**，避免打断任务。
- 告警去重：同一级别每 24h 最多一次（settings 存 `audit.last_warn_at` / `last_alert_at`）。
- 「强提醒」语义：仅提示 + `audit status` 标红，不阻断会话与写入（审计不能因容量停摆）。

### 3.5 导出水位

- 每次成功导出后写 `settings`：`audit.last_export_at`、`audit.last_export_id`、`audit.last_export_path`。
- 默认全量导出；`--since-id` / `--since-time` 支持增量，manifest 记录起点。**不删除**库内记录（ADR 0016 D1）。
- 若用户连续增量导出，`audit status` 提示「距上次导出新增 N 行」。

## 4. 建议

1. 采用 A（导出时链）+ `flate2` + 内核 RPC + manifest sidecar；CLI 三个命令 `status/export/verify`。
2. 告警用 `audit/alert` 通知 + 状态栏，不阻断；阈值从 `settings` 读，24h 去重。
3. 导出用只读第二连接、上界 `MAX(id)`；导出后写水位，不删数据。
4. 实现顺序：`Store::audit_stats` / 只读导出函数 → CLI `status/export/verify` → 内核 RPC → 视图状态栏 → 告警检测。
5. 验收：
   - 5 万行导出 + `verify` 通过；手改一行/删一行/改 manifest 计数均能报错。
   - 导出期间并发写入不报 `database is locked`，写入 p95 无可感退化。
   - 阈值调小到 1 MB 后能触发一次告警、24h 内不重复；`audit status` 显示正确。
   - 导出文件 `0600`，内容不含命令原文 / env 值 / MCP 参数原文。

## 5. 裁定结果（2026-11-25）

用户采纳 §4 全部建议，固化于 [ADR 0017](../../decisions/0017-audit-export-and-alerts.md)（U21）：

1. hash 链**导出时计算**（D1）；v6 落库链留待后续。
2. 告警接受「状态栏 + CLI，不弹窗、不阻断」，24h 去重（D4）。
3. 导出入口**先进 CLI**（`audit status/export/verify`），UI 只做状态展示（D3）。
4. 接受引入 `flate2` 1.1.11 直接依赖（rust backend）；已实测经 rsproxy 构建 2.2s，crate 文件已缓存，离线解析需先有索引缓存（D2）。
