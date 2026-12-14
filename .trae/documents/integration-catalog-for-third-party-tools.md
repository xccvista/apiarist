# 整理 apiarist 编排 / 接口 / 文档 / skill：面向第三方工具与 agent IDE 的统一集成入口

## Context（为什么做）

用户希望把 apiarist 的编排能力、RPC 接口、文档、skill 整理成第三方工具或 agent IDE
（Trae / Claude Code / Cursor / 本地模型编排器等）可**读取和调用**的形态。

现状缺口（探索结论）：

- **RPC 面没有机器可读清单**：约 130 个方法散落在
  `crates/apiarist-core/src/endpoint/dispatch/` 的 28 个域文件里，唯一权威来源是
  match 臂字符串字面量；`capability/manifest.rs` 只是能力账本，不描述 RPC。
- **没有对外集成文档**：协议契约最全的是内部设计稿
  `docs/design/tech/03-protocol-api.md`（FACT 级），但无「第三方怎么接入」的入口；
  编排域用法散在 README、`tech/15-orchestration-domain.md`、多份 ADR 中。
- **skill 绑定在 `.trae/skills/`**（6 个 apiarist 系 skill）+ `~/.workbuddy/skills/rust-best-practices`，
  无统一索引，非 Trae 系工具发现不了。
- **任务卡派发协议只存在于脚本里**：`scripts/run_card.py` 读 `scripts/cards/*.json`
  （字段 id/crate/mode/goal/facts/where/read/anchors/files_allow/forbid/must_contain/…），
  输出 JSON 收据（changed_files/edits/verification/leftovers），无 schema 文档。

接入事实（已核对源码）：

- 内核 `apiarist serve` 绑定 127.0.0.1 临时端口单条 WebSocket（`/ws`），JSON-RPC 2.0 变体；
  运行信息 `{port, token, pid}` 写入 `<data_dir>/endpoint.json`（0600）。
- CLI 有通用透传：`apiarist rpc <method> <json>`（`crates/apiarist-cli/src/commands/rpc.rs`）——
  这是对 agent IDE 最低成本的调用路径。
- 编排 RPC 六件域：`orchestration/scope/*`（9 个）、`orchestration/task/*`（11 个）、
  `orchestration/status|export|reset|roles|schedule/*|chaos*|event/list`；
  配套 `inbox/*`（审批）、`permission/*`（授权）、`worktree/*`、`events/since`。

## 交付物（全部为文档 + 1 个生成脚本，不动 Rust 代码）

新建目录 `docs/integration/`，共 3 个文件 + 2 处现有文件的小改：

### 1. `docs/integration/README.md` — 对外集成指南（人读 / agent 读双友好）

章节：

1. **apiarist 是什么**：一段定位 + 两层「编排」的区分（产品运行时编排 = orchestrator RPC；
   开发工作流派卡 = run_card.py，两层依据不同文档，别引错——对齐 AGENTS.md §5 的口径）。
2. **三种接入路径**（按成本排序）：
   - `apiarist rpc <method> '<json>'` CLI 透传（agent IDE 推荐，零握手）；
   - WebSocket + `endpoint.json` 发现 + 首帧 `initialize`+token 握手（深度集成，
     指向 `docs/design/tech/03-protocol-api.md` 取帧格式/错误/通知细节）；
   - Rust 内 `apiarist_core::client`（库集成）。
3. **编排域调用流程**（外部 agent 当 worker 的完整时序）：
   `orchestration/scope/list|create` → `orchestration/task/create|list|claim` →
   `heartbeat` 续租 → `artifact` 交付 → `verdict`/`await|resume|answer` →
   `orchestration/event/list` 追事件；定时走 `orchestration/schedule/*`；
   审批走 `inbox/*` + `permission/*`；worktree 隔离走 `worktree/*`（合并必须进收件箱）。
   每一步给方法名 + 一句话 + 关键参数出处（dispatch 域文件行号链接）。
4. **任务卡派发协议**（开发层）：cards JSON 字段表 + JSON 收据字段表 + 五条门禁 +
   「产出一律经门禁才合入」纪律，链接 README「本地模型任务派发」节与 run_card.py。
5. **文档索引表**：精选 ~15 份（协议 03、工具与 MCP 07、编排域 15、ADR 0002/0010/0019/0020、
   worktree 两份 spec、rust-test-authoring-spec、plugin-and-capability-boundary 等），
   列 路径 / 职责 / FACT-DESIGN 状态。
6. **skill 索引表**：`.trae/skills/` 6 个 + `rust-best-practices`，列 名称 / 触发条件 /
   路径 / 引用的仓库文档。
7. **安全红线**：审批超时排序（客户端必须 > 内核 300s）、不得绕门禁、项目作用域隔离、
   审计只追加、写意图单写者。

### 2. `docs/integration/manifest.json` — 机器可读能力清单（脚本生成）

结构（键稳定，供第三方程序解析）：

```jsonc
{
  "schema_version": 1,
  "generated_from": "<git commit>",          // 脚本写入
  "connection": {                             // 静态：接入方式三路径 + endpoint.json 说明
    "cli": "apiarist rpc <method> <json>",
    "websocket": { "discovery": "<data_dir>/endpoint.json", "path": "/ws", "handshake": "initialize + token" },
    "protocol_doc": "docs/design/tech/03-protocol-api.md"
  },
  "rpc": [ { "domain": "orchestration/task", "method": "orchestration/task/claim",
             "source": "crates/apiarist-core/src/endpoint/dispatch/orchestration_task_execution.rs" } ... ],
  "orchestration_flows": { ... },             // 静态：scope/task/schedule/inbox 四条时序（数组形式）
  "skills": [ { "name", "description", "path", "refs": [docs...] } ],   // 自动解析 SKILL.md frontmatter
  "docs": [ { "path", "role", "status" } ],   // 静态精选清单 + 存在性校验
  "task_card": { "fields": [...], "receipt_fields": [...] }              // 静态：卡片与收据 schema
}
```

- `rpc` 与 `skills` 两段**自动提取**（零漂移）；其余为脚本内静态段，改动即改脚本重生成。
- RPC 提取规则：扫 `dispatch/*.rs` 中 `"([a-z_]+(/[a-z_0-9]+)+)"` 字面量（含
  `"a" | "b" =>` 多臂与 `method == "…"` 比较），按前缀分域去重排序；
  已知误报源（事件名如 `scope.paused` 无 `/`，天然不命中）在脚本注释说明。

### 3. `scripts/gen_integration_manifest.py` — 生成与防漂移

- 默认：重新生成 `docs/integration/manifest.json` 并写回。
- `--check`：重生成后与在库文件 diff，有漂移 exit 1（供 CI / 派发前自查；
  **不进 pre-commit**，保持五条门禁不变）。
- 附带链接自检：README.md / manifest 里引用的仓库内路径必须存在。
- 风格对齐 `scripts/unwrap_scan.py`（stdlib-only、`--gate`/`--check` 习惯、中文输出）。

### 4. 现有文件小改（各 1 处入口链接）

- `README.md`：在「本地模型任务派发」节顶部或目录处加一小节/一行
  「对外集成（第三方工具 / agent IDE）→ docs/integration/README.md」。
- `AGENTS.md` §5「进一步阅读」：加一行指向 `docs/integration/README.md`
  （仓内 agent 也能发现对外口径；不动其他内容）。

## 实施顺序

1. 写 `scripts/gen_integration_manifest.py`（RPC 提取 + skill frontmatter 解析 + 静态段模板）。
2. 跑生成 `docs/integration/manifest.json`，人工核对方法数与 dispatch 源码 grep 一致
   （预期 ~130；`grep -oE '"[a-z_]+(/[a-z_0-9]+)+"' dispatch/*.rs | sort -u` 交叉验证）。
3. 写 `docs/integration/README.md`（引用 manifest 与既有文档，不复制协议细节，只给入口）。
4. README.md / AGENTS.md 各加一行入口。
5. `python3 scripts/gen_integration_manifest.py --check` 通过。

## 明确不做

- 不写 MCP server / 不改内核代码 / 不动 dispatch（本次是「整理」，不是新接口）。
- 不给 130 个方法逐个手写参数契约（参数细节以 03-protocol-api.md 与 dispatch 源码为准，
  manifest 只保证方法名清单零漂移；编排域高频方法在指南里给关键参数）。
- 不进 pre-commit 门禁（`--check` 是可选自查）。
- 不动 `.trae/skills/` 内容本身（只索引，不搬运、不改写）。

## 验证

- `python3 scripts/gen_integration_manifest.py && python3 -c "import json;json.load(open('docs/integration/manifest.json'))"` 通过。
- manifest 的 `rpc` 方法集合与 `grep -oE` 交叉验证一致（脚本 --check 亦覆盖）。
- 指南中所有 `file:///` 与相对路径链接存在（脚本自检）。
- 纯文档 + Python 改动：pre-commit 对无 `.rs` 改动的提交自动跳过编译类门禁，
  但仍完整跑一遍 `bash .githooks/pre-commit` 确认全绿后再提交。