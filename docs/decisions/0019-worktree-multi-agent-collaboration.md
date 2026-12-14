# ADR 0019 · worktree 多 agent 协作隔离

日期：2026-12-07 · 状态：`USER` 裁定（用户要求「这个也可以作为默认的一个 plugin，先检查项目是否启用了 git，如果启用了 git 可以加入这个 worktree 的多 agent 协作方式」）
影响：L1 内核新增 `worktree/` 模块、`worktree/*` RPC 族、审批动作白名单、模型工具面、第一方能力位
关联：[ADR 0004](0004-session-workspace-and-asset-governance.md) D2/D3（并行写冲突）、[ADR 0013](0013-asset-governance-baseline.md) D1（共享路径仲裁）、[ADR 0018](0018-first-party-intent-default-on.md) D1/D2（第一方默认启用）

## 1. 背景

用户指出的痛点：**多个 agent 任务并发时存在文件编辑冲突**。核实代码后根因有三条，全部是事实而非推测：

1. **编排任务没有任何工作目录字段**。`TaskSpec`（`orchestrator/task_spec.rs:8-22`）、`TaskInput`（`state/types_inputs.rs:158-184`）、`TaskRow`（`state/types_core.rs:180-207`）都无 cwd / workdir / workspace / repo。目录只有两级：`project.root_dir` 与 `session.working_dir`。
2. **`command` 类子任务全部共写项目根，零互斥**。`worker/command.rs:153-162` 的 `workdir()` 取 `project.root_dir`，无 root_dir 回落内核进程目录；同一 scope 下并发的多个 command 任务写的是同一个目录。`llm` 类子任务则各建 worker 子会话、各自自动分配 `data_dir/workspaces/<session-id>`（`orchestrator/dispatch.rs:38-51` + `worker/loop_chat/mod.rs:50`），彼此不重叠但**与项目根无关**，等于看不到用户代码。
3. **内核零 git 感知**。`crates/` 下 grep `git` / `worktree` 在源码里零命中，所有 Cargo.toml 无 git 类依赖。

这正是 ADR 0004 D2 后半句「采用文件级锁或等效机制，**保证与其他 agent 并行时不冲突**」与 D3「并行写冲突」被列为 P1/P2/P3 集中解决项时留下的缺口：现有的 `write_intents` 逐文件单写者（ADR 0013 D1）只在**会话工作目录外**生效（`tools/fs/write.rs:62`），而多个 command 任务共写项目根这件事，既有机制根本没有覆盖——它们不走文件工具，走的是进程 spawn。

本 ADR 裁定用 git worktree 补这个缺口，并把它做成**默认启用的第一方 plugin**。

## 2. 裁定

### D1 载体与启用：第一方 plugin，默认启用

- 实现位于新建的 `crates/apiarist-core/src/worktree/`，不做成外部插件。能力位 `kind='plugin'`、`scope='builtin'`、`source='builtin'`、`id='worktree'`、`triggers: []`。
- **不能**用 `kind='skill'`：`capability::assemble` 对 skill 必挂一条斜杠命令，会凭空往命令面板塞一条 `/worktree`（同 ADR 0018 D1 的理由）。
- 注册照抄 `endpoint/intent/asset.rs:86-115` 的形状：已登记则原样返回（**不覆盖用户启停选择**），登记后 `set_capability_enabled(true)`。
- 启动接线在 `server/mod.rs:99-110` 追加第四个 `ensure_*`，失败用 `.ignore_with_log("worktree 能力位注册失败")`——与既有三个 `ensure_*` 同口径，单个失败不阻断启动。
- 沿用 ADR 0018 D2 的三条硬边界：① 只允许内核自带代码注册即启用；② 注册幂等且不覆盖用户选择；③ 关闭态下 system 拼装与接入前逐字节等值——**本能力天然满足第三条**，它不向 system 注入任何内容，只在用户展开治理抽屉或模型显式调用工具时才产生输出。
- 开关复用既有 RPC `capability/list|get|enable`，**不新增能力管理方法名**。

### D2 git 探测口径：自动、懒执行、固定 argv、降级显式

- **无用户配置**：对 `project.root_dir` 自动探测，结果只读呈现。用户不需要、也不应该去「启用 git」。
- 探测项与超时（每条独立超时，失败即降级、不重试）：

| # | 命令（固定 argv，一律 `-C <root_dir>`） | 超时 | 产出 |
|---|---|---|---|
| 1 | `git --version` | 3s | git 是否安装 |
| 2 | `git -C <root> rev-parse --is-inside-work-tree` | 5s | 是否工作树 |
| 3 | `git -C <root> symbolic-ref --short HEAD` | 5s | 当前分支 |
| 4 | `git -C <root> status --porcelain` | 10s | 是否干净 + 改动条数 |
| 5 | `git -C <root> rev-parse HEAD` | 5s | 基线 commit（unborn 分支非零退出 → `head: null`，不算失败） |

- **不经 shell、不走 `tools::shell_invocation`**：参数全是内核常量。对比 `worker/command.rs:61` 之所以走 shell 解析，是因为命令文本来自用户/模型；探测没有这个面，引入 shell 语义只会扩大注入面。
- 用 `tokio::process::Command` + `tokio::time::timeout`。`std::process::Command` 无超时原语，而「探测绝不拖垮启动与主轮」是硬要求（对齐 ADR 0018 D5 的降级口径）。
- **缓存只在内存**（TTL 30s），**不落库**：探测是派生态，真相源在仓库本身。失效条件：任何 worktree 原语执行、`root_dir` 变更、能力位启停、进程重启。
- 三种降级统一形状 `{available: false, reason, message}`：`git_not_installed` / `root_missing` / `not_a_repository`。`message` 直接进视图卡片正文，**不做错误码翻译**（与全仓「错误以面向用户的中文文案直接呈现」一致）。
- **探测不入启动关键路径**：启动只做能力位注册（零外部调用），探测由 RPC 与视图展开时触发。

### D3 worktree 落位：`<data_dir>/worktrees/<project-id>/wt-<n>`

分支名 `apiarist/wt-<n>`，由内核生成，调用方不能指定。`n` 取现有 `refs/heads/apiarist/wt-*` **分支**的最大号 + 1——查分支引用而不是查工作区列表，因为 `remove` 保留分支，而 `git worktree list --porcelain` 只列已检出的工作区（三个实测坑与正确命令见 spec §3）。

**这一条与「放进用户项目目录」的直觉相反，理由是硬的。** 若落在 `<project.root_dir>/.worktrees/`：

1. `endpoint/session.rs:104-143` 的 `assign_working_dir` 只校验「与其他会话目录不重叠」与「不是内核数据目录」，**不校验 `project.root_dir`**——所以「用户会话的 working_dir 绑成项目根」是合法且常见的配置。
2. 此时 `tools/fs/paths.rs:85-94` 的 `is_other_session` 会对**任何** worker 写自己的 worktree 返回 `true`（目标被那个用户会话目录覆盖）。
3. 而 `tools/fs/gate.rs:29-37` 的 worker（`audit_only`）分支**只查 `is_other_session`，没有「先判是否在自己 working_dir 内」的短路**——非 worker 路径在 :43 才有这个短路。结果是直接 `Denied(Refused)`，硬拒且不弹审批，用户看不到原因。

把 worktree 放到 `data_dir` 下则天然绕开全部三条：

- 不在 `workspaces_root`（`data_dir/workspaces`）之下 → `is_other_session` 第一个分支不命中；
- 任何会话目录都不可能覆盖它——`session.rs:137-141` 禁止把内核数据目录（或其上级/下级）绑为会话工作目录 → 第二个分支也不命中。

附带好处：用户项目目录保持洁净（不改 `.gitignore`、不写 `.git/info/exclude`）；worktree 目录被误删也不丢提交——分支引用存在项目 `.git` 的公共 ref 里，删的只是工作副本。

代价（明确接受）：worktree 不在用户项目的文件浏览器里，入口是 apiarist 界面与 `git worktree list`。

> **与 `docs/design/git-worktree-isolation-spec.md` 的分层**：那份管的是**开发工作流**（人 / 本地模型在 apiarist 之外派任务卡，worktree 落 `<repo>/.worktrees/`，编排者手工合并）；本 ADR 管的是**产品运行时**（apiarist 内核进程内派发 agent 任务，落 `data_dir/worktrees/`，人工批准后内核执行合并）。两者只共享「一任务一分支一 worktree、合并是显式事件」这条原则，路径、权限、裁定通道全部不同，**不得互相引用为依据**。

### D4 隔离层零改动：本能力兑现 ADR 0004 D2，不收窄它

由 D3 直接推出。各角色写 worktree 内文件时的**既有**行为，一律不改：

| 角色 | 既有行为 | 改动 |
|---|---|---|
| worker 子会话（`audit_only`） | `is_other_session` false → `Allowed(Auto)`，免审批，落 `orch.worker.tool` 审计 | 无 |
| 主会话 | 目标在 working_dir 外 → `gate.rs:99-111` 弹 `Need::Fs`，`file_scope` 记父目录前缀，用户批准一次即整棵子树免问 | 无 |
| 写意图记账 | `write.rs:62` 判定在 working_dir 外 → **仍走 `claim_write_intent`** | 无 |

因此对既有 ADR 的关系是：

- **ADR 0004 D2**：跨会话硬边界原封不动。本能力是在兑现它后半句「保证与其他 agent 并行时不冲突」——把「冲突」从运行时的静默互踩，换成物理上不同目录 + 显式合并事件。**不是收窄**。
- **ADR 0013 D1**：共享路径仲裁的「乐观写集 + 文件级锁 + 内核唯一写句柄」三条全部保留。`write_intents` 在 worktree 内继续记账不是冗余：各任务 worktree 路径天然不同 → 无冲突；万一绑定出错让两个任务共用一个 worktree，逐文件单写者仲裁立刻兜住。**删掉它只会少一层保护**。
- **ADR 0016 / 审计**：每次原语执行都落审计事件（见 D6/D9），符合「所有写操作必须完整落审计日志」。

### D5 脏基线：允许建 + 显式回执

`worktree/add` 一律从 HEAD 拉基线，**不因工作区脏而拒绝**。

理由：拒绝会让这个功能对「常年脏」的用户直接不可用（本仓自身的开发工作流就是常年脏）；而安全性有兜底——`git merge` 自身会拒绝覆盖主工作区的未提交改动，冲突发生在合并时而不是写入时。

代价必须显性化：任务看不到基线里的未提交改动。三处回执，缺一不可：

1. `worktree/add` 返回体带 `warnings: [...]`；
2. 审计 `worktree.add` 的 detail 记 `dirtyBase` / `dirtyCount`；
3. 合并审批卡正文显示同一条警告——批准合并的人必须在看到它的那一刻看到它。

### D6 合并必须人工批准

**不自动合并。** 复用既有审批收件箱三段式（申请只登记 / 白名单裁定 / 批准后执行），零新通道：

1. **申请**：仿 `approval/requests.rs` 登记收件箱条目，`payload.action = "worktree.merge"`，用 `find_pending` 去重，审计 `worktree.merge.request`。RPC `worktree/merge` **只登记不执行**，返回形状对齐 `project/archive`（`endpoint/dispatch/project_lifecycle.rs:186`）。
2. **白名单与目标解析**：`approval/consts.rs` 的 `SUPPORTED_ACTIONS` 由 `[&str; 5]` 扩为 6 项加 `"worktree.merge"`；`approval/item_resolution.rs:20-29` 的 `target_id_of` 加映射 `"worktree.merge" => "worktreePath"`。裁定通道即现有 `inbox/decide`。
3. **执行**：`approval/apply.rs:25` 的 match 加分支，cwd = 主线根、`git merge --no-ff <branch>` 固定 argv。审计 `worktree.merge.approved` / `worktree.merge.denied`。

**冲突不抛错**：按 `apply.rs` 既有口径回 `{ok: false, error: "合并冲突：<文件列表>"}`，worktree 与分支原样保留供人工处置（与 `project.archive` 失败回显同构）。被拒则一切原状、可再申请。

**worker 不得发起合并**：在 `worker/loop_chat/mod.rs` 的工具过滤处把 `worktree_request_merge` 排除。理由与仓内开发工作流 spec 的 I4 一致——合并是裁定行为，执行者不能自己批自己的改动。

超时排序：本通道走收件箱**异步**裁定，不经过 `permission::ask` 的 300s 等待，因此不触碰 AGENTS.md §4「等审批通道自身的超时必须严格大于内核 300s」那条排序约束；但视图侧收件箱轮询若设超时，仍须遵守该排序。

### D7 状态归属：不新增表

- **存在性真相源 = git**：`worktree/list` 直接读 `git worktree list --porcelain`。
- **历史真相源 = 审计**：`worktree.add` / `worktree.merge.request` / `worktree.merge.approved` / `worktree.merge.denied` / `worktree.remove`。
- `taskId` 只进审计 detail，**不建绑定表**。

理由：新增 `task_worktrees` 表会带来「DB 与 git 双真相源漂移」（DB 说有、磁盘已删），与本仓「单一真相源 + 派生只读视图」的惯例相左（知识投影同理）。若后续确实需要按任务查询，再单独起一波加 v26 迁移，不塞进本能力。

### D8 模型工具面：两个薄封装，不暴露裸 git

- `worktree_status`（只读，参数 `{}`，projectId 从会话绑定取）
- `worktree_request_merge`（参数 `{worktreePath}`，只登记审批）

注册点：`tools/mod.rs:147` 的 `definitions()` 内 `defs.extend(worktree::definitions())`（参照 :239-240 的 orch / web），执行分支插在 :258 的 `match name` 之前。

**免 `Need::Exec` 的三点论证**（写进工具 description）：

1. 所有子进程由内核原语以固定 argv 发起，模型无法注入命令文本——`Need::Exec` 防的是任意命令，这里没有该面；
2. 唯一副作用（合并申请）本身不执行动作，执行权在人工批准（D6）；
3. 与 `orch_create` 免确认先例同构（`tools/mod.rs:270-271` 注释）。

**不提供的工具**：`worktree_exec`、`git`、任意命令执行。模型想跑 git 命令只能走 `run_script`，那条路照旧受 `Need::Exec` 门控——本能力不新开旁路。

### D9 RPC 契约：域 `worktree/*`

| 方法 | 入参 | 出参要点 |
|---|---|---|
| `worktree/probe` | `projectId` | D2 形状 + `branch` / `dirty` / `dirtyCount` |
| `worktree/list` | `projectId` | `worktrees: [{path, branch, head, dirty}]` |
| `worktree/add` | `projectId`，可选 `taskId` | 新建条目 + `warnings`（D5） |
| `worktree/remove` | `projectId`, `worktreePath` | worktree 脏则拒绝；干净但分支未合并则保留分支并提示 |
| `worktree/merge` | `projectId`, `worktreePath` | 只登记审批，`{ok: true, pending: true, item}` |

**越权面收敛**：`add` **不接受路径与分支名入参**，`wt-<n>` 与 `apiarist/wt-<n>` 全部由内核生成。仍保留一个命名校验函数（拒绝绝对路径、盘符、`..`、控制字符、`git check-ref-format --branch` 非法名），口径注释指向 `capability/manifest.rs:208-231` 的 `is_relative_safe_path`，供未来放开自定义名时复用。

错误一律 `anyhow` 中文文案 → `error_frame`，**不引入 thiserror**（AGENTS.md §2）。新增方法同步登记 `docs/design/tech/03-protocol-api.md` §5，流程见 `docs/design/tech/02-code-structure.md` §7.1。

### 能力位 manifest

- `commands[]`：一条 `worktree-overview`（title「worktree 隔离状态」、risk `low`、effect `none`），prompt 指引「先用 `worktree_status` 看现状再决定动作」。**不给「立即合并」命令**——合并按钮在收件箱卡片上（D6）。
- `views[]`：一条，slot 选 **`governance-drawer`**（`capability/consts.rs:3-8` 四选一中唯一治理向；worktree 隔离是项目治理，不是会话检查）。
- **卡片只能承载静态说明文本，不能承载活数据**：`ui/app/contributed_views.rs:27-99` 的 `render_contributed_views` 只把 manifest 里的 `content` 与 `items` 原样渲染成只读卡片，不执行脚本、不提供可点击动作、渲染时不发 RPC。所以 items 写的是「这是什么 / 路径约定 / 合并需人工批准 / 怎么查现状」这类**恒定文案**，不是「当前分支 / 活跃数 / 待批数」这种会变的值。
- 活数据的三条出口，全部走既有通道，**不新增视图刷新面**：
  1. `worktree/probe` / `worktree/list` RPC —— 谁要谁查（CLI、模型工具）；
  2. `worktree_status` 模型工具 —— 结论进会话流，用户在对话里看到；
  3. **待批合并进收件箱卡片** —— `worktree/merge` 在 `endpoint/frames.rs:22` 的 `domain_area_for_method` 里映射到 `Some("inbox")`，而 `ui/app/doc_view_state.rs:278` 已有 `"inbox" => refresh_inbox`，**审批路径零视图改动**。
- `worktree/add` / `worktree/remove` 一期**不登记**域刷新区：没有活数据视图可刷，二者把新状态放在自己的返回体里，调用方当场可见。将来若加实时卡片，再补登记。
- **项目未启用 git**：能力位保持 `enabled`、`status='valid'`——探测是能力的一部分，探测结果是数据不是故障。卡片静态文案不受影响（它本来就不显示状态），`worktree/*` RPC 返回统一中文错误。**不在能力中心显示为失败**。

## 3. 后果

- 内核首次获得 git 感知能力。新增的都是**固定 argv 的只读或受控写**子进程调用，不引入 git 库依赖（无 `git2`），也不引入 shell。
- `data_dir` 开始承载用户代码的工作副本。磁盘占用与项目规模成正比；`worktree/remove` 是唯一的回收出口，**没有自动过期**——不做自动回收，因为未合并的 worktree 里可能有未提交的工作。
- 并发冲突从「运行时静默互踩」变成「合并时显式冲突 + 人工裁定」。这是本能力的全部价值，也是它的代价：用户会看到合并冲突这件事本身，而不是它被偷偷化解。
- 能力关闭（`capability/enable`）后，`worktree/*` RPC 与两个工具全部 no-op，system 拼装与接入前逐字节等值（ADR 0018 D2 硬边界③）。
- 本能力**不解决** `command` 类子任务共写项目根的问题——那需要编排器按 scope 自动隔离（任务执行前建 worktree、把 cwd 指进去），是另一条裁定，不在本 ADR 范围内。本能力提供的是原语与呈现，让模型/用户**可以**为单个任务开隔离区。