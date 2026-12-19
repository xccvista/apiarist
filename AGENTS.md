# apiarist — agent 工作约定

> 面向所有进入本仓库的 agent（含本地模型派发的任务卡）。**动 Rust 代码前先读本文件。**

先读[文档地图](docs/README.md)与[协作指南](CONTRIBUTING.md)，只取本卡相关的现行条目。
原生界面是现状，V2 是目标，旧底稿同号 FR 不复用。禁止将台账、研究和原型示例当成任务或发布事实。
真实模型地址、用户配置、密钥与运行数据留在仓库外。

## 0. 强制：加载 rust-best-practices skill

任何 Rust 代码的**新写、重构、review**，第一步都加载仓内 [rust-best-practices](.agents/skills/rust-best-practices/SKILL.md)并按其工作流执行。这是默认技能，
不需要用户显式点名，也不允许以「改动很小」为由跳过。

该 skill 的核心红线（违反任意一条即不得交付）：

- 生产代码零 `unwrap()` / `expect()` / `panic!` / `todo!` / `unimplemented!`（测试内允许）
- 零 `unsafe`；确需保留时逐条写 `// SAFETY:` 注释并向用户单独说明
- 所有 `Result` 显式处理，禁止 `let _ =` 丢弃 must_use 值
- `cargo fmt --all` + `cargo clippy --all-targets -- -D warnings` + `cargo test` 全绿

### 测试用例编写的默认要求

Rust 代码写完、进入补测试 / 写测试环节时，**默认**按下面两样执行，不需要用户显式点名，
也不允许以「改动很小」为由跳过：

1. `apiarist-test-case-design` skill —— 先出用例清单、再落自动化，结论必须有证据；
   不允许跳过清单直接堆用例。
2. [docs/design/rust-test-authoring-spec.md](docs/design/rust-test-authoring-spec.md) ——
   分层落点、命名（裸描述句、无 `test_` 前缀）、AAA 结构、断言、夹具、依赖替身、
   反模式与交付前自查表（T1–T13）。

两者互补：skill 管「用例怎么设计」，spec 管「代码怎么写得合本仓」。
门禁与基线口径仍以 §1、§3 为准（测试要求是准确可靠地覆盖功能，见 §3）。

## 1. 门禁：提交即验证，不靠自觉

克隆后执行 `git config core.hooksPath .githooks` 并检查是否生效。
暂存区含 Rust 源码或 Cargo 清单 / 锁文件变更时，pre-commit 跑五项固定门禁；另有一项条件性能门禁。任一失败即阻断提交。纯文档另跑协作指南的文档检查。

```bash
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings   # 零警告
bash scripts/check_rs_lines.sh                          # 单文件 < 300 行
python3 scripts/unwrap_scan.py --gate                   # 生产 panic 点 = 0
python3 scripts/perf_gate.py --gate                     # 性能回归预算（B7；仅根 Cargo.toml / Cargo.lock 或内核 src 改动时由 pre-commit 触发）
```

- agent **不得**用 `git commit --no-verify` 绕过门禁，除非用户明确要求。
- 门禁失败一律先修代码。不要把「稍后处理 lint」当作交付状态。
- **全量回归的运行时机制（2026-12-09 用户裁定）**：开发迭代与单卡验收只跑定向检查
  （`cargo test -p <crate> --lib <模块路径>`、fmt/clippy 限受影响 crate、卡内断言）；
  **`cargo test --workspace` 全量回归在每个编排批次最后一个任务结束后统一跑一次**，
  对发现的问题再修复。本条不改变 pre-commit 钩子：代码提交仍触发五条全量门禁。

## 2. 本仓对 skill 的三处覆盖（冲突时以本节为准）

skill 是通用规范，本仓有三处已经做出不同的技术决定。**照抄 skill 会把它们改回去。**

| skill 的建议 | 本仓的实际做法 | 理由 |
|---|---|---|
| 错误处理用 `thiserror` 枚举 | 统一 `anyhow::Result`；**`thiserror` 依赖已删除，不要加回来** | 内核/CLI/GUI 三端共用，错误以「面向用户的中文文案」直接呈现，不需要按变体分支处理。曾评估过引入结构化错误枚举，结论是收益不及成本。 |
| 零 `unsafe` | 仅保留已有平台 FFI（`client/job.rs`、`client/guard.rs`、`client/ensure.rs`、`runtime/mod.rs`、`view/ui/lifecycle.rs`），全部带 `// SAFETY:` 论证 | 进程组/Job Object 回收是 ADR 0014 D6 的实现依赖，无法用 safe API 替代。新增 unsafe 必须向用户单独说明。 |
| 日志用 `env_logger` | core 自带零依赖 stderr logger（`apiarist_core::logging`），两个二进制入口 `init_stderr()` | core 是 lib，不希望为日志引入额外依赖树。级别用 `RUST_LOG` 控制。 |

## 3. 本仓自定编码惯例（skill 未覆盖，易写错）

- **「跑一轮 agent」只有一份实现**：`crates/apiarist-core/src/agent/turn.rs::run_turn`。
  主会话（`endpoint::prompt`）与编排 worker（`worker::loop_chat`）都是适配层。
  **禁止再抄第二份循环 / 收集器 / 工具批**——历史上 worker 那份就是从主会话抄的，
  抄漏了 `finish` 与 `interrupted`，于是 worker 无从知道「这轮被 `max_tokens` 截断」。
  两条路径的差异一律写成 `TurnPolicy` / `TurnSampling` / `TurnRequest` 的字段，
  循环体内**不得出现 `if worker`**。裁定与理由见 [ADR 0020](docs/decisions/0020-agent-execution-api.md)。
- **不要给 worker 加回整轮超时**。判活看「有没有输出」不看「有没有跑完」：
  停摆由 provider 的**空闲**超时兜（每读到数据就重置），空转由 `agent/liveness.rs`
  的循环输出判定拦。120s 硬超时掐死过合法生成（实测一轮写代码 210s，94% 是思考）。
- **单轮输出预算（max_tokens）一律 32768，禁止调低**（2026-12-09 用户裁定）：
  预算含思考与正文。缩小任务，不靠降低预算避免截断。既有落点：
  `worker/loop_chat` `MAX_TOKENS`、`worker/impl_backend`
  verify/verify_window、`AppConfig::default().max_tokens`、strata 档
  `min_max_tokens()`；新增模型调用同样不得低于该值（唯一例外：意图识别、压缩摘要
  这类显式 effort=low 压思考的小 JSON 调用）。
- **取 SQLite 连接只走 `Store::conn()`**。禁止再写 `self.conn.lock().unwrap()`。
- **锁毒化策略只写在 `sync_ext`**：`MutexExt::lock_recover` / `RwLockExt::read_recover` /
  `write_recover`。不要在业务代码里手写 `unwrap_or_else(|e| e.into_inner())`。
- **可容忍的次要失败**用 `.ignore_with_log("中文短句说明丢了什么")`（`crate::logging::LogErr`），
  不要用 `let _ =` 静默吞掉。失败语义即「对端已消失」（如 `out_tx.send`）时保留 `let _ =`
  并写一行注释说明为何静默。主流程错误仍必须 `?` / 显式分支。
- **创建/落库类方法 ≥7 参数**改具名入参结构体（见 `state/types_inputs.rs` 的 `*Input`），
  函数体首行解构。单列更新（`set_xxx` / `mark_xxx`）与 ≤6 参数保持位置参数。
  **新代码禁止再加 `#[allow(clippy::too_many_arguments)]`**，除非注释写明字段集为何不重合。
- **单文件 < 300 行**。超限按职责拆目录模块（`X/mod.rs` + 职责文件 + `X/tests/`）；
  目录模块下子模块可直接读祖先私有字段，**不需要**批量升 `pub(crate)`。
- 命名：文件按**职责/表归属**命名，禁止 `misc.rs`、`helpers.rs`、`utils.rs` 这类杂物间，
  更禁止 `xxx_1.rs` 这类编号名（P2 已清零，不得回退）。
- **颜色必须先入语义 token 表，新代码禁止再写 `rgb(常量)`**（对标 Zed 声明式主题，见
  `docs/research/agent-ux-benchmarks.md` §4）。token 层落地前，「切换主题/配色方案」
  不进命令面板——只换一半比不换更糟。
- **测试的唯一要求是准确可靠地覆盖 apiarist 各项功能**（2026-12-11 用户裁定；
  此前「只增不减」表述系臆造，作废）。零断言、名不副实、无法甄别回归的用例
  必须修正或删除；不可靠用例比没有用例更糟。基线数字只作观测，以实跑为准。
  按测试命令的实际 passed / failed / ignored 报告，不用源码匹配数代替（含 GPUI 测试）。
- **无头 UI 测试走 `crates/apiarist-view/src/ui/tests_harness/` 基座**：渲染真实 `ApiaristView`
  + 假内核（`KernelClient`），不要新写影子 `Harness`。可交互元素的 `.debug_selector()`
  必须同时登记进 `ui/test_selectors.rs` 契约表（kebab-case、只用稳定键、禁用中文文案）；
  模型可读写的 JSON 场景放 `crates/apiarist-view/tests/ui/scenarios/`，
  资产盘点用 `bash scripts/ui_test_inventory.sh --gate`。

## 4. 改动纪律

- 搬移类改动（拆文件、挪函数）必须做到**纯搬移**：用 `git show HEAD:<旧文件>` 抽函数体
  逐行比对，确认「丢失 0 / 内容变化 0」，再跑门禁。
- 批量文本转换脚本必须能处理 rustfmt 的尾随逗号与跨行调用；转换后**以编译器
  `E0061` 等报错定位漏网**，不信任脚本自述。脚本把文件改坏了就回滚重跑，不要在损坏文件上打补丁。
  ⚠️ **回滚目标必须是「跑前快照」而不是 HEAD**：本仓常年脏（多波改动不 commit），
  `git checkout --` 等于抹掉未提交成果（见 `session-tab-fix-plan-for-local-model.md` §17.3 的事故）；
  改文件前先把它抄到 `target/`，失败按快照还原。
- **等审批通道自身的超时必须严格大于内核 `permission::ask::APPROVAL_TIMEOUT_SECS`（300s）**。
  判定权在内核：客户端的 fetch / 心跳 / 轮次超时若更短，会先把仍在等待的请求渲染成假终态
  （卡片显示已判否、内核还在等）。新增任何一条覆盖审批等待的超时都要复核这个排序
  （`docs/research/agent-ux-benchmarks.md` §1.2、§5）。
- 不改 RPC 方法名 / JSON 字段 / UI 行为。
- **依赖按需要引入**（2026-12-05 用户改判，原「不引入新依赖或改动依赖版本，除非用户明确要求」
  一条作废）。缺能力就加，不为「零新增依赖」牺牲功能。引入时必须在交付说明里写清 crate 名、
  版本、用途，以及它带来的新构建面——平台相关 crate（FFI、系统对话框、 portal）要单独点出
  来并说明降级行为。不顺手升级无关依赖的版本。
- 工作分支统一命名 `agent/<任务号>`（如 `agent/V2-01`；历史 `refactor/*` 仅存量，不再新建），
  保持 `git status` 干净；push 由人操作，agent 可协助准备 PR 材料。

## 5. 进一步阅读

- [Rust 自查表](.agents/skills/rust-best-practices/references/checklist.md) — 交付前逐条自查表（结论以表格附在回复末尾）
- 既有豁免仅按需查 `docs/design/refactor-tasks-for-local-model.md` 的具体登记，历史任务不自动重派。
- [协作指南 §3](CONTRIBUTING.md) — 本地模型编排、纠偏提示、验收与私有配置边界。同模型纠偏不算独立反审，反审须换模型和干净会话
- `docs/integration/README.md` — 对外集成指南：第三方工具 / agent IDE 读取和调用
  apiarist 的统一入口（编排 RPC 时序、线协议接入、任务卡派发协议、文档与 skill 索引；
  机器可读清单 `docs/integration/manifest.json` 由 `scripts/gen_integration_manifest.py` 生成）
- worktree 隔离分**两层，互不替代**，别引错依据：
  - **开发工作流层**（在 apiarist 之外派任务卡给人 / 本地模型）：
    `docs/design/git-worktree-isolation-spec.md` + `apiarist-worktree-isolation` skill —
    worktree 落 `<repo>/.worktrees/`，任务分支 `agent/<任务号>`，编排者手工合并，
    禁止并发时共写主线工作区；push 由人操作，agent 可协助准备 PR 材料。
  - **产品运行时层**（apiarist 内核给用户的并发 agent 任务开隔离区）：
    `docs/decisions/0019-worktree-multi-agent-collaboration.md`（裁定）+
    `docs/design/worktree-collab-spec.md`（实现契约）—
    worktree 落 `<data_dir>/worktrees/<projectId>/`，合并走审批收件箱人工批准。
    两层只共享「一任务一分支一 worktree、合并是显式事件」这条原则，路径与裁定通道全部不同。
