# worktree 多 agent 协作能力 · ADR + spec 规划

## Context

apiarist 产品里多个 agent 任务并发时存在文件编辑冲突。根因已定位到代码：

- **编排任务没有任何工作目录字段**——`TaskSpec`（[task_spec.rs:8-22](/crates/apiarist-core/src/orchestrator/task_spec.rs)）、`TaskInput`（[types_inputs.rs:158-184](/crates/apiarist-core/src/state/types_inputs.rs)）、`TaskRow`（[types_core.rs:180-207](/crates/apiarist-core/src/state/types_core.rs)）都无 cwd/workdir/repo。
- **`command` 类子任务全部共写项目根**：[command.rs:153-162](/crates/apiarist-core/src/worker/command.rs) 的 `workdir()` 取 `project.root_dir`，无 root_dir 回落内核进程目录，**同 scope 下多个 command 任务之间零互斥**。
- **内核零 git 感知**：`crates/` 下 grep `git` / `worktree` 在源码里零命中，所有 Cargo.toml 无 git 类依赖。
- 现有隔离都是「会话目录」粒度：跨会话目录硬边界（[gate.rs:29-37](/crates/apiarist-core/src/tools/fs/gate.rs)、[paths.rs:85-94](/crates/apiarist-core/src/tools/fs/paths.rs)）+ 目录外文件的 `write_intents` 逐文件单写者（[write.rs:62](/crates/apiarist-core/src/tools/fs/write.rs)）。

用户裁定（四项，已确认）：① git 自动探测 `project.root_dir`；② 深度做到「探测 + 内核 worktree 原语」，模型不手敲 git；③ 合并**必须人工批准**；④ 本轮只交付 ADR + spec，代码下一波。

预期成果：一份 ADR 把范围与边界钉死，一份 spec 作为下一波实现的接口契约，代码派发时不必再做架构判断。

---

## 本轮交付物（两个文件，均为文档）

| 文件 | 内容 |
|---|---|
| `docs/decisions/0019-worktree-multi-agent-collaboration.md` | 沿用 ADR 0018 的 D1–D6 结构，裁定 D1–D9（见下） |
| `docs/design/worktree-collab-spec.md` | 实现契约：模块划分、探测口径、RPC 逐方法契约、工具面、审批接线、测试策略、分波表 |

顺带：`AGENTS.md` §5「进一步阅读」加一行指向这两份文档（与上一轮 `git-worktree-isolation-spec.md` 并列，并注明**两者管的是不同层面**——那份管本地模型派发工作流，这份管产品运行时）。

---

## 关键设计裁定（ADR 0019 草案）

### D1 载体与启用：第一方 plugin，默认启用

照抄 ADR 0018 D1/D2 路线，注册模板逐字参照 [asset.rs:86-115](/crates/apiarist-core/src/endpoint/intent/asset.rs)：

- `kind='plugin'`（**不能** `kind='skill'`，否则 `capability::assemble` 会凭空往命令面板塞斜杠命令）、`scope='builtin'`、`source='builtin'`、`id='worktree'`、`triggers: []`。
- 注册幂等：已登记则原样返回，不覆盖用户启停选择（ADR 0018 D2 硬边界②）。
- 注册即 `set_capability_enabled(true)`。
- 启动接线在 [server/mod.rs:99-110](/crates/apiarist-core/src/server/mod.rs) 追加第四个 `ensure_*`，失败用 `.ignore_with_log("worktree 能力位注册失败")`。
- 硬边界③（关闭态 system 拼装逐字节等值）**天然满足**：本能力不向 system 注入任何内容。

### D2 探测：懒执行、固定 argv、三种降级显式文案

| # | 命令（固定 argv，一律 `-C <root_dir>`，不经 shell） | 超时 | 产出 |
|---|---|---|---|
| 1 | `git --version` | 3s | git 是否安装 |
| 2 | `git -C <root> rev-parse --is-inside-work-tree` | 5s | 是否工作树 |
| 3 | `git -C <root> symbolic-ref --short HEAD` | 5s | 当前分支（unborn 非零退出 → `branch: null`，不算失败） |
| 4 | `git -C <root> status --porcelain` | 10s | 是否干净 + 改动条数 |

- **不经 shell**：参数全是内核常量，引入 shell 语义只扩大注入面。对比 [command.rs:61](/crates/apiarist-core/src/worker/command.rs) 走 `shell_invocation` 是因为命令文本来自用户/模型。
- 用 `tokio::process::Command` + `tokio::time::timeout`（`std::process` 无超时原语，会威胁「不拖垮启动/主轮」红线）。
- 缓存只在内存（TTL 30s），**不落库**——探测是派生态，真相源在仓库本身。失效条件：任何 worktree 原语执行、root_dir 变更、能力位启停、进程重启。
- 降级统一形状 `{available:false, reason, message}`：`git_not_installed` / `root_missing` / `not_a_repository`，message 直接进视图卡片正文，不做错误码翻译。
- **探测不入启动关键路径**：启动只做能力位注册（零外部调用），探测由 RPC 与视图展开时触发。

### D3 worktree 落位：`<data_dir>/worktrees/<project-id>/wt-<n>`，分支 `apiarist/wt-<n>`（用户已裁定）

**这是本设计最重要的一条，且与「放进用户项目目录」的直觉相反。理由是硬的：**

若落在 `<project.root_dir>/.worktrees/`，会踩死在既有隔离边界上：

1. [session.rs:104-143](/crates/apiarist-core/src/endpoint/session.rs) 的 `assign_working_dir` 只校验「与其他会话目录不重叠」与「不是 data_dir」，**不校验 project.root_dir**——所以「用户会话的 working_dir 绑成项目根」是合法且常见的配置。
2. 此时 [paths.rs:85-94](/crates/apiarist-core/src/tools/fs/paths.rs) 的 `is_other_session` 会对**任何** worker 写自己的 worktree 返回 true（目标被该用户会话目录覆盖）。
3. 而 [gate.rs:29-37](/crates/apiarist-core/src/tools/fs/gate.rs) 的 worker（`audit_only`）分支**只查 `is_other_session`，没有「先判是否在自己 working_dir 内」的短路**（非 worker 路径在 :43 才有这个短路）→ 直接 `Denied(Refused)`，硬拒且不弹审批。

把 worktree 放到 `data_dir` 下则天然绕开全部三条：

- 不在 `workspaces_root`（`data_dir/workspaces`）之下 → `is_other_session` 第一个分支不命中；
- 任何会话目录都不可能覆盖它——[session.rs:137-141](/crates/apiarist-core/src/endpoint/session.rs) 禁止把 data_dir（或其上级/下级）绑为工作目录 → 第二个分支也不命中；
- 于是 **D4 成立：隔离层零改动**。

附带好处：用户项目目录保持洁净（不改 `.gitignore`、不写 `.git/info/exclude`）；worktree 目录被误删也不丢提交（分支引用存在项目 `.git` 的公共 ref 里）。代价：worktree 不在用户项目的文件浏览器里，入口是 apiarist 界面与 `git worktree list`——可接受。

**与上一轮 `docs/design/git-worktree-isolation-spec.md` 的分层（两份文档必须各管一层，不得互相引用为依据）**：

| | 开发工作流 spec（上一轮） | 本 spec（产品运行时） |
|---|---|---|
| 谁在跑 | 人 / 本地模型派任务卡，**在 apiarist 之外** | apiarist 内核进程内，agent 任务由编排器派发 |
| worktree 落位 | `<repo>/.worktrees/wt-N` | `<data_dir>/worktrees/<project-id>/wt-N` |
| 为什么 | 执行者就在仓库里干活，放仓内最直觉，且它本来就要改仓内文件 | 执行者在用户项目之外，写进用户仓库会污染 + 踩 D3 的硬边界 |
| 谁合并 | 编排者手工 `git merge` | 人工批准 → 内核 `apply.rs` 执行 |

两者唯一的共同点是「一任务一分支一 worktree、合并是显式事件」这条原则；路径、权限、裁定通道全部不同。spec 里要写明这张表，避免后续 agent 把两份文档混用。

### D4 隔离层零改动（对 ADR 0004 D2 / 0013 D1 无收窄）

由 D3 直接推出，逐条说明各方现状行为：

| 角色 | 写 worktree 内文件时的既有行为 | 是否改动 |
|---|---|---|
| worker 子会话（`audit_only`） | `is_other_session` false → `Allowed(Auto)`，免审批，落 `orch.worker.tool` 审计 | 不改 |
| 主会话 | 目标在 working_dir 外 → [gate.rs:99-111](/crates/apiarist-core/src/tools/fs/gate.rs) 弹 `Need::Fs`，`file_scope` 记父目录前缀，用户批准一次即整棵子树免问 | 不改 |
| 写意图记账 | [write.rs:62](/crates/apiarist-core/src/tools/fs/write.rs) 判定在 working_dir 外 → **仍走 `claim_write_intent`** | 不改 |

`write_intents` 保留不是「没清理」，而是**白捡一层保护**：各任务 worktree 路径天然不同 → 无冲突；万一绑定表出错让两个任务共用一个 worktree，逐文件单写者仲裁立刻兜住。ADR 0013 D1 的「目录内独占」语义原封不动。

### D5 脏基线：允许建 + 显式回执（用户已裁定）

`worktree/add` 一律从 HEAD 拉基线，**不因脏而拒绝**。理由：拒绝会让功能对「常年脏」的用户直接不可用；而安全性有兜底——`git merge` 自身会拒绝覆盖主工作区的未提交改动。

代价必须显性化：任务看不到基线里的未提交改动。三处回执：

- `worktree/add` 返回体带 `warnings: [...]`；
- 审计 `worktree.add` 的 detail 记 `dirtyBase` / `dirtyCount`；
- 合并审批卡正文显示同一条警告。

### D6 合并必须人工批准：复用审批收件箱三段式

零新通道，三处扩展（形状逐字对齐既有五个动作）：

1. **申请**：仿 [requests.rs](/crates/apiarist-core/src/approval/requests.rs) 登记收件箱条目，`payload.action = "worktree.merge"`，`find_pending` 去重，审计 `worktree.merge.request`。RPC `worktree/merge` 只登记不执行，返回形状对齐 `project/archive`。
2. **白名单与目标解析**：[consts.rs](/crates/apiarist-core/src/approval/consts.rs) 的 `SUPPORTED_ACTIONS` 由 `[&str; 5]` 扩为 6 项加 `"worktree.merge"`；[item_resolution.rs:20-29](/crates/apiarist-core/src/approval/item_resolution.rs) 的 `target_id_of` 加 `"worktree.merge" => "worktreePath"`。裁定通道即现有 `inbox/decide`。
3. **执行**：[apply.rs:25](/crates/apiarist-core/src/approval/apply.rs) 的 match 加分支，cwd=主线根、`git merge --no-ff <branch>` 固定 argv。**冲突不抛错**，按 apply.rs 既有口径回 `{ok:false, error:"合并冲突：<文件>"}`，worktree 与分支原样保留供人工处置。被拒则一切原状、可再申请。

worker 不得发起合并：在 [loop_chat/mod.rs](/crates/apiarist-core/src/worker/loop_chat/mod.rs) 的工具过滤处把 `worktree_request_merge` 排除（对齐仓内 spec I4「任务分支只能由编排者合并」）。

### D7 状态归属：不新增表

- **存在性真相源 = git**：`worktree/list` 直接读 `git worktree list --porcelain`。
- **历史真相源 = 审计**：`worktree.add` / `worktree.merge.request` / `worktree.merge.approved` 事件。
- `taskId` 只进审计 detail，不建绑定表。

理由：新增 `task_worktrees` 表会带来「DB 与 git 双真相源漂移」问题（DB 说有、磁盘已删），而本仓惯例是单一真相源 + 派生视图（知识投影同理）。若后续需要按任务查询，再单独起一波加 v26 迁移，不塞进本能力。

### D8 模型工具面：两个薄封装，不暴露裸 git

- `worktree_status`（只读，参数 `{}`，projectId 从会话绑定取）
- `worktree_request_merge`（参数 `{worktreePath}`，只登记审批）

注册点：[tools/mod.rs:147](/crates/apiarist-core/src/tools/mod.rs) `definitions()` 内 `defs.extend(worktree::definitions())`（参照 :239-240 的 orch/web），执行分支插在 :258 的 `match name` 前。

**免 `Need::Exec` 的三点论证**（写进工具 description 与 ADR）：① 所有子进程由内核原语以固定 argv 发起，模型无法注入命令文本，`Need::Exec` 防的任意命令面不存在；② 唯一副作用（合并申请）本身不执行动作，执行权在人工批准（D6）；③ 与 `orch_create` 免确认先例同构。

### D9 RPC 契约：域 `worktree/*`

| 方法 | 入参 | 出参要点 |
|---|---|---|
| `worktree/probe` | `projectId` | D2 形状 + `branch` / `dirty` / `dirtyCount` |
| `worktree/list` | `projectId` | `worktrees:[{path, branch, head, dirty}]` |
| `worktree/add` | `projectId`，可选 `taskId` | 新建条目 + `warnings`（D5） |
| `worktree/remove` | `projectId`, `worktreePath` | worktree 脏则拒绝；干净但分支未合并则保留分支并提示 |
| `worktree/merge` | `projectId`, `worktreePath` | 只登记审批，`{ok:true, pending:true, item}` |

**越权面收敛**：`add` **不接受路径与分支名入参**，`wt-<n>` 与 `apiarist/wt-<n>` 由内核生成（n 取 `git worktree list --porcelain` 里现有 `apiarist/wt-*` 的 max+1）。仍保留一个命名校验函数（拒绝绝对路径、盘符、`..`、控制字符、`git check-ref-format --branch` 非法名），口径注释指向 [manifest.rs:208-231](/crates/apiarist-core/src/capability/manifest.rs) 的 `is_relative_safe_path`，供未来放开自定义名时复用。

错误一律 `anyhow` 中文文案 → `error_frame`，不引入 thiserror（AGENTS.md §2）。新增方法同步登记 [03-protocol-api.md](/docs/design/tech/03-protocol-api.md) §5，流程见 [02-code-structure.md §7.1](/docs/design/tech/02-code-structure.md)。

### 能力位 manifest

- `commands[]`：一条 `worktree-overview`（title「worktree 隔离状态」、risk `low`、effect `none`），prompt 指引「先看 probe 再决定动作」。**不给「立即合并」命令**——合并按钮在收件箱卡片上。
- `views[]`：一条，slot 选 **`governance-drawer`**（[consts.rs:3-8](/crates/apiarist-core/src/capability/consts.rs) 四选一中唯一治理向）。items ≤6：git 可用性 / 当前分支 / 是否干净 / 活跃 worktree 数 / 待批合并数。渲染走 [contributed_views.rs:27-99](/crates/apiarist-view/src/ui/app/contributed_views.rs) 只读卡片。
- **项目未启用 git**：能力位保持 `enabled`、`status` 保持 `valid`（探测是能力的一部分，不是失败），view items 渲染降级文案，`worktree/*` RPC 返回统一中文错误。

---

## 下一波实现路线（spec 里要落成表格）

| 波 | 内容 | 派发性 |
|---|---|---|
| W1 | `worktree/probe.rs`：探测 + 解析纯函数 + 单测（不调真 git） | 可派发 |
| W2 | `worktree/primitives.rs` + `naming.rs`：add/list/remove/merge 原语，固定 argv、超时、审计 | 可派发 |
| W3 | `endpoint/dispatch/worktree.rs` + `dispatch/mod.rs` 挂载 + 03-protocol-api.md §5 | **禁止派发**（新增 RPC 语义） |
| W4 | 审批三处扩展（consts / item_resolution / apply）+ `worktree.merge` 端到端集成测试 | **禁止派发**（裁定语义） |
| W5 | 能力位注册（抄 asset.rs）+ server 接线 + governance-drawer 卡片 | 可派发 |
| W6 | `tools/worktree.rs` + worker 工具过滤 + 无头 UI 场景 | 可派发 |

模块落点：新建 `crates/apiarist-core/src/worktree/`（与 `orchestrator/`、`permission/` 平级——endpoint、worker、tools 三方都要用，挂在任何一家下面都会造成反向依赖）。文件划分遵守单文件 < 300 行与「禁止杂物间命名」：`mod.rs` / `probe.rs` / `primitives.rs` / `naming.rs` / `merge_request.rs` / `manifest.rs` / `tests/`。

**测试策略**：集成测试在 `crates/apiarist-core/tests/` 内用 TempDir 现场 `git init` + 固定 argv 提交，**不放二进制 fixture**（随 git 版本漂移）；git 缺失时逐条早退为 `Ok` + log，不用 `#[ignore]`（ignored 有基线计数负担）。UI 侧走 `crates/apiarist-view/src/ui/tests_harness/` 假内核回 probe/list JSON，验 governance-drawer 卡片与降级文案。测试基线 586 只增不减。

---

## 验证方式（本轮）

文档类交付，验证靠自查 + 事实复核：

1. ADR 与 spec 里每条现状引用都能在当前代码里核到（本轮已核：`SCHEMA_VERSION = 25`、`SUPPORTED_ACTIONS` 5 项、`Sandbox{workspaces_root, session_dirs, trash_root}`、`gate.rs` worker 分支无 working_dir 短路、`assign_working_dir` 不校验 root_dir）。
2. D3 的落位论证链完整：session.rs:137-141 禁止 data_dir 绑定 → worktree 不可能被任何会话目录覆盖 → `is_other_session` 恒 false。
3. 与既有文档不冲突：`docs/design/git-worktree-isolation-spec.md`（开发工作流）与本 spec（产品运行时）在 AGENTS.md 里明确分层，术语不混用。
4. 不跑门禁（无代码改动）；下一波 W1 起每波跑五条门禁。

---

## 裁定状态

D1–D9 全部已定，其中 D3（落位 `data_dir/worktrees/`）与 D5（脏基线允许建 + 显式警告）经用户确认。

唯一遗留：**能力位 id 暂取 `worktree`**。`capabilities.id` 是表主键的一部分（[schema_migrations_v11_v16.rs:88-106](/crates/apiarist-core/src/state/schema_migrations_v11_v16.rs)），定了就改不得——W5 落码前若你想换成 `worktree-isolation` 之类更明确的名字，现在说。