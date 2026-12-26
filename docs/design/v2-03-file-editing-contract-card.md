# V2-03/V2-08 · O25 页面标签与编辑契约实现卡（第一批：内核文件读写契约）

日期：2026-12-20 · 状态：**已执行**（内核契约已实现，2026-12-20；视图与三视图待后续卡） · 依据：[ADR 0039](../decisions/0039-page-tabs-and-markdown-editing.md)、[开发指南](../requirements/development-guide.md) FR-SHELL-11 / FR-SHELL-13 / O25、[V2 契约](../requirements/ui-v2-contract.md) V2-03 / V2-08

> 本卡已执行（内核第一批，2026-12-20）：实现与验证记录见 §11；视图态 v2、页面栏与 Markdown 三视图仍属后续卡（§10）。

## 1. 目标 / 非目标

- **目标**：按 ADR 0039 D3 / D6 落内核侧文件读写契约：新增 `asset/read`（读取正文并返回**磁盘当前内容**摘要）与 `asset/save`（带 `expectedHash` 做外部写入冲突检测，冲突不覆盖并返回当前摘要）；成功路径复用既有写意图 + 旧内容快照 + 审计。旧 `asset/get`、`asset/update` 行为与返回结构不变。
- **非目标**（后续卡）：`view-state.json` v2 与页面栏 / 文件页只读（V2-03、V2-08）；Markdown 原文 / 分栏 / 预览三视图与预览快照；「同步到编辑稿」（FR-SHELL-13 后半）；内置浏览器页（ADR 0036，探针暂缓）；不改 `asset/update` 语义，不给它偷偷加冲突校验。

## 2. 基线与输入（2026-12-20 回读）

| 项 | 事实 | 证据 |
|---|---|---|
| 旧写入 RPC | `asset/update {assetId, body, sessionId?}` → `assets::update_text`；**不校验磁盘当前内容是否被外部改写** | `endpoint/dispatch/asset.rs:77`、`assets/text.rs:81` |
| 写入流程 | `update_text`：状态 / 会话 / 文本判定 / 2MB 上限 → `claim_write_intent` → `snapshot_old`（回收区 `edit-snapshot`）→ `std::fs::write` → `update_asset_content` → `commit_write_intent` → 审计 `asset.update` | `assets/text.rs:81-171` |
| 读取现状 | `asset/get` 只返回元数据 `{detail:{asset,refs,events}}`，无正文；视图直接 `std::fs::read_to_string` 读盘（预览截前 200KB） | `assets/refs.rs:43`、`ui/app/asset_edit.rs:69`、`ui/app/doc_view_state.rs:118` |
| 资产表 | `assets` 已有 `content_hash`、`size`、`updated_at`；`update_asset_content` 同时更新三者 | `state/schema_migrations_v7_v10.rs:107-122`、`state/assets_lifecycle.rs:66` |
| 摘要与常量 | `audit::sha256_hex(&[u8])` 产出 64 位小写 hex；`MAX_INLINE_EDIT_BYTES = 2 * 1024 * 1024`；文本判定 `assets::is_text_asset` | `audit/record.rs:21`、`assets/consts.rs:11`、`assets/text.rs:52` |
| 分层约束 | 视图层不得直接落盘（FR-ASSET-06）；业务状态留内核、视图持投影与界面状态（NFR-P1） | `development-guide.md` |
| 接口目录 | `docs/integration/manifest.json` 由 `scripts/gen_integration_manifest.py` 从 dispatch 自动提取；改 RPC 后须重生成并 `--check` | 协作指南 §4 |

## 3. 范围 / 禁区

- **只改**：`crates/apiarist-core/src/assets/`（`text.rs` 或按职责新增 `text_io.rs`，`mod.rs` 重导出）、`endpoint/dispatch/asset.rs`、`assets/tests/`、`docs/integration/manifest.json`（生成）与受影响文档（见 §8）。
- **禁区**：不新增 SQLite 表、不改 `SCHEMA_VERSION`；不改 `asset/get`、`asset/update` 的入参、返回与审计动作名；不改 `assets::update_text` 的既有行为；不改视图层（本批视图仍按原方式读盘，下一卡切换）；不新增依赖（沿用 `sha2`、`anyhow`、`serde_json`、`rusqlite`）；生产代码零 `unwrap()` / `expect()` / `panic!` / `unsafe`。

## 4. 数据模型

无新表、无迁移。冲突检测不落库：`expectedHash` 与磁盘实际摘要均来自文件内容；数据库 `assets.content_hash` 仅记录最近一次内核写入的摘要，**不作为读取或冲突判定的依据**（外部写入后数据库摘要会过期）。

## 5. 行为规则

1. **`asset/read`（内核读正文）**
   - 入参 `assetId` 必填；资产不存在 / 状态为 `deleted` / `tombstone` 时报错；`scratch` / `artifact` / `archived` 可读（只读预览允许）。
   - 非文本资产（`is_text_asset` 为假）报错「非文本资产不支持读取」；文件不存在报错「资产文件不存在」。
   - 读取文件原始字节（不是 `read_to_string` 的宽松解码）；超过 `MAX_INLINE_EDIT_BYTES` 报错「文本资产过大（>2MB），不支持读取」；非 UTF-8 报错「文件不是 UTF-8 文本」。
   - 返回 `content`（原文字符串）、`contentHash = sha256_hex(磁盘字节)`、`path`、`assetId`、`updatedAt`（取 `assets.updated_at`）。
   - 只读操作，不写审计、不改库、不申请写意图。
2. **`asset/save`（带基准摘要的保存）**
   - 入参 `assetId`、`body`、`expectedHash`、可选 `sessionId`（沿用 `asset/update` 口径：空或缺失记 `user`）。
   - `expectedHash` 必填且必须是 64 位小写 hex；缺失 / 空串 / 格式不合法直接报错「缺少或无效的 expectedHash（请先读取当前内容摘要）」，不读盘、不写入。
   - 前置校验与 `update_text` 一致：资产存在且为 `scratch` / `artifact`、所属会话仍为 `active`（若绑定会话）、文本资产、`body.len() <= MAX_INLINE_EDIT_BYTES`、文件存在。
   - 读取磁盘当前内容并计算 `actualHash`：`actualHash != expectedHash` → **返回冲突结果** `{saved:false, conflict:{currentHash: actualHash}}`，不申请写意图、不落快照、不写文件、不写审计；`body` 不落盘（草稿由视图保留）。
   - `actualHash == expectedHash` → 复用现有写入链路：`claim_write_intent` → `snapshot_old`（旧内容快照入回收区）→ `std::fs::write` → `update_asset_content` → `commit_write_intent` → 审计（动作名 `asset.update`，detail 追加 `"mode":"save"` 与 `"expected_hash"`；`asset/update` 的 detail 保持原样）。返回 `{saved:true, asset, contentHash: sha256_hex(body)}`。
   - 写意图冲突（另一编辑者持有）沿用原错误文案；落盘 / 账本失败沿用原有回滚与中止写意图路径。
   - **已知边界（不掩饰）**：从读盘算摘要到 `std::fs::write` 之间存在外部写入窗口，写意图只约束 apiarist 自身编辑者，不能阻止外部进程在窗口内改写；单用户本地场景接受该风险并在实现注释写明，不引入文件锁。
3. **兼容**
   - `asset/update` 行为不变（仍无冲突检测），内部可改为调用共享写入函数并传 `None` 守卫；`asset/get` 返回不变。
   - 读写的哈希口径统一为 `sha256_hex` 对 UTF-8 字节的摘要，与 `update_asset_content` 写入的 `content_hash` 一致，确保 `asset/read` → `asset/save` 首尾相接。
4. **视图配合（不在本卡实现）**：冲突后视图用 `asset/read` 取当前正文，与本地草稿并列展示，由用户选择保留 / 覆盖 / 另存；内核只负责「不静默覆盖」。

## 6. 接口（RPC，扩展 `asset/*`）

> 命名按 ADR 0039 D6；具体入参 / 出参在此落地。错误沿用统一 `-32000` 中文 message；冲突是**正常结果**（`saved:false`），不是错误帧。

| 方法 | 入参 | 出参 | 失败 |
|---|---|---|---|
| `asset/read` | `{assetId}` | `{assetId, path, content, contentHash, updatedAt}` | 资产不存在 / 已删除或墓碑 / 非文本 / 文件不存在 / 超过 2MB / 非 UTF-8 |
| `asset/save` | `{assetId, body, expectedHash, sessionId?}` | 成功 `{saved:true, asset, contentHash}`；冲突 `{saved:false, conflict:{currentHash}}` | 缺少或无效 `expectedHash` / 资产不存在或只读态 / 会话已结束 / 非文本 / 超过 2MB / 文件不存在 / 写意图冲突 / IO 失败 |

- 旧 `asset/get`、`asset/update` 原样保留；`manifest.json` 由脚本重生成，不手改。
- 若 `text.rs` 追加后超过 300 行，按职责拆出 `assets/text_io.rs`（读 / 冲突校验 / 共享写入）并在 `mod.rs` 重导出，`update_text` 留在 `text.rs` 作旧入口薄包装。

## 7. 测试用例清单（先清单、后自动化）

| # | 用例 | 断言 |
|---|---|---|
| T1 | 读文本资产 | `asset/read` 返回原文、`path`、`contentHash == sha256_hex(文件字节)`、`updatedAt`；不改库、不写审计 |
| T2 | 读的拒绝面 | 非文本资产、文件缺失、`deleted` / `tombstone` 状态、超过 2MB、非 UTF-8 各自报错且不返回正文 |
| T3 | 外部改写后读到的摘要 | 资产落库后直接改磁盘文件，`asset/read` 返回**磁盘当前内容**的摘要（不是过期库摘要） |
| T4 | 正常保存 | `expectedHash` 与磁盘一致：写入新正文、更新 `size` / `content_hash` / `updated_at`、旧内容快照入回收区、审计 `asset.update` 且 detail 含 `mode=save` 与 `expected_hash`、返回新 `contentHash` |
| T5 | 外部写入冲突 | 落库后外部改盘，再以旧摘要保存：返回 `{saved:false, conflict:{currentHash}}`；文件内容仍为外部版本；无新快照、无新审计、无写意图残留 |
| T6 | 缺失 / 非法 `expectedHash` | 缺失、空串、非 64 位 hex 均报错，文件与库均不变 |
| T7 | 状态与会话守卫 | `archived` 资产保存被拒；绑定已结束会话的资产保存被拒（与 `update_text` 同口径） |
| T8 | 写意图冲突 | 另一编辑者持有写意图时保存报错，文件内容不变 |
| T9 | 文件被外部删除 | 保存返回文件不存在错误，不重建文件、不写库 |
| T10 | 超大正文 | 超过 2MB 的 `body` 保存被拒，不落盘 |
| T11 | 旧接口回归 | `asset/update` 仍不校验磁盘摘要、返回与审计 detail 不变；既有 `assets::tests` 全绿 |
| T12 | RPC 分发与清单 | 两方法经 `dispatch_asset_1` 可达；未知方法仍回 UNHANDLED；重生成 `manifest.json` 后 `--check` 通过 |

反例与边界：空文件（`content` 为空串、摘要为空串的 sha256）可读可存；`contentHash` 大小写敏感，只接受小写 hex；冲突结果不写审计但可被调用方记录。

## 8. 交付与文档同步

- 代码：内核读写函数、dispatch 两个方法、测试。
- 文档：`docs/integration/manifest.json` 重生成；[开发指南](../requirements/development-guide.md) FR-SHELL-13 状态在**仅内核契约落地时**改为「【部分实现】内核 `asset/read` / `asset/save` 冲突检测已落；视图页面栏、三视图与同步编辑稿待后续卡」并写证据；[原生界面基线](../requirements/ui-specification.md) §7.1 对应行同步；ADR 0039 保持已接受，不重写。
- 命令与结果如实记录；未测项单列。

## 9. 门禁（按 AGENTS.md §1 与协作指南 §4）

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p apiarist-core --lib assets
cargo test -p apiarist-core --lib dispatch
bash scripts/check_rs_lines.sh
python3 scripts/unwrap_scan.py --gate
python scripts/check_docs.py
python scripts/test_check_docs.py
python scripts/gen_integration_manifest.py --check
```

单卡只跑定向测试；批次末统一 `cargo test --workspace` 与 `python3 scripts/perf_gate.py --gate`（根 Cargo.toml / 内核 src 改动时由 pre-commit 触发）。提交前 `git diff --cached --check`，只暂存本卡文件。

## 10. 后续卡（本卡完成后）

1. **视图态 v2 与页面栏 / 文件页只读（V2-03、V2-08）**：视图卡见 [V2-03/V2-08 页面标签与文件页视图卡](v2-03-page-tabs-view-card.md)（已执行，2026-12-22）。`view-state.json` 升 v2（按项目 `pages` + `active_page`，旧文件缺字段按工作台默认恢复）；页面栏与文件页用 `asset/read` 取正文、不再直接读盘；关闭未保存页确认、切项目隔离、隐藏页不响应 `Ctrl+S`。
2. **Markdown 三视图与同步编辑稿（FR-SHELL-13）**：原文 / 分栏 / 预览、滚动联动、预览基于打开时快照、外部写入冲突并列展示（消费 `asset/save` 冲突结果与 `asset/read`）、「同步到编辑稿」只写编辑草稿不发布（编辑稿契约随 O23）。
3. **内置浏览器内容页（FR-SHELL-12）**：依赖 ADR 0036 探针 P1–P6（暂缓，待 Linux 环境）。

## 11. 执行记录（2026-12-20）

- 分支 / 基线：在主工作区直接执行（分支 `refactor/V2-01-readonly-intake`，HEAD `ea8e592`，改动未提交；未另开 worktree）。
- 交付：
  - 内核读写：`crates/apiarist-core/src/assets/text_io.rs`（`AssetText`、`SaveResult`、`read_text`、`save_text`、`write_text`）；`assets/text.rs` 的 `update_text` 改为委托无守卫写入，行为与返回结构不变；`assets/mod.rs` 导出。
  - 分发：`endpoint/dispatch/asset.rs` 新增 `asset/read` 与 `asset/save`（冲突返回 `{saved:false, conflict:{currentHash}}`）。
  - 测试：`assets/tests/text_io.rs`（读取与摘要）与 `assets/tests/text_io_save.rs`（保存、冲突、守卫、旧入口兼容）。
  - 生成物：`docs/integration/manifest.json` 重生成（184 个 RPC 方法、20 域）。
- 测试：`cargo test -p apiarist-core --lib assets` → 24 passed。
- 门禁：`cargo fmt --all -- --check` 通过；`cargo clippy -p apiarist-core --all-targets -- -D warnings` 通过；`bash scripts/check_rs_lines.sh` PASS（全部 < 300 行）；`python3 scripts/unwrap_scan.py --gate` 门禁通过；`python scripts/gen_integration_manifest.py --check`、`python scripts/check_docs.py`、`python scripts/test_check_docs.py`、`git diff --check` 通过。
- 未测项 / 后续：`view-state.json` v2、页面栏与文件页只读（改用 `asset/read`）、Markdown 三视图与「同步到编辑稿」（§10）；批次末统一 `cargo test --workspace` 尚未运行。
