# worktree 多 agent 协作 · 实现契约（spec）

> 裁定依据：[ADR 0019](../decisions/0019-worktree-multi-agent-collaboration.md)（D1–D9）。本文只给**实现契约**，不重复裁定理由。
> 读者：下一波落码的人 / 本地模型。本文是接口契约，**不是**任务卡；派发前仍要按仓内七段式切卡。
> 分层警告：本文管**产品运行时**。`docs/design/git-worktree-isolation-spec.md` 管**开发工作流**（apiarist 之外派任务卡），两者路径与裁定通道不同，不得互相引用为依据（ADR 0019 D3 末注）。

## 0. 一句话形状

内核新增 `worktree/` 模块：探测项目 git 可用性 → 提供 add/list/remove/merge 四个原语（固定 argv、不暴露裸 git）→ 合并走既有审批收件箱人工批准 → **静态**使用说明进第一方 plugin 能力位的治理抽屉卡片，**活数据**经 `worktree/*` RPC 与模型工具出（卡片渲染时不发 RPC，见 §7）。**隔离层（`gate_fs` / `is_other_session` / `write_intents`）零改动。**

## 1. 模块落点与文件划分

新建 `crates/apiarist-core/src/worktree/`，与 `orchestrator/`、`permission/` 平级。

**为什么不平级挂在 endpoint / worker / tools 之下**：`endpoint/dispatch/`、`worker/`、`tools/` 三方都要用它，挂在任何一家下面都会造成反向依赖。

| 文件 | 职责 | 行数预算 |
|---|---|---|
| `mod.rs` | 模块根 + `ensure_worktree_capability()` + re-export | < 80 |
| `types.rs` | `ProbeOutcome` / `WorktreeEntry` 等结构体。错误一律 `anyhow::Result` + 中文文案，**不建错误枚举**（AGENTS.md §2：thiserror 依赖已删除，不要加回来） | < 120 |
| `probe.rs` | git 探测：进程调用 + 内存缓存 + 失效钩子 | < 200 |
| `probe_parse.rs` | porcelain / status / rev-parse 输出的**纯函数解析**（不调 git，单测主战场） | < 150 |
| `primitives.rs` | `add` / `list` / `remove` / `merge` 四个原语：固定 argv、超时、审计 | < 280 |
| `naming.rs` | `wt-<n>` / `apiarist/wt-<n>` 生成与校验 | < 100 |
| `merge_request.rs` | 审批申请登记 + 批准后执行（仿 `approval/requests.rs` + `approval/apply.rs`） | < 200 |
| `manifest.rs` | plugin manifest 常量（§7） | < 120 |
| `asset.rs` | 能力位注册（逐字仿 `endpoint/intent/asset.rs:86-122`） | < 120 |
| `tests/mod.rs` | 目录测试模块根 | — |
| `tests/parse.rs` | 解析纯函数单测（字符串 fixture） | — |
| `tests/naming.rs` | 命名校验单测 | — |
| `tests/primitives_git.rs` | 真 git 集成单测（TempDir 现场 `git init`） | — |

约束照 AGENTS.md §3：单文件 < 300 行；禁止 `misc.rs` / `helpers.rs` / `utils.rs` 这类杂物间命名；目录模块下子模块可直接读祖先私有字段，**不需要**批量升 `pub(crate)`。

RPC 侧新增 `crates/apiarist-core/src/endpoint/dispatch/worktree.rs`，按链式 match 惯例挂进 `endpoint/dispatch/mod.rs`（新 `mod worktree;` + 一段分派调用，参照既有 30 个域文件的挂法），未命中仍落 `UNHANDLED` 哨兵。

## 2. git 探测实现契约（ADR D2）

### 2.1 进程调用

```rust
// 固定 argv，不经 shell，不走 tools::shell_invocation
tokio::process::Command::new("git")
    .args(["-C", root, "rev-parse", "--is-inside-work-tree"])
    // 包 tokio::time::timeout，超时按降级处理，不重试
```

- 探测项共 **5 条命令**，逐条的命令文本与超时见 ADR 0019 D2 表（`--version` / `rev-parse --is-inside-work-tree` / `symbolic-ref --short HEAD` / `status --porcelain` / `rev-parse HEAD`）。本节只规定**调用方式**，不重复命令清单，避免两处漂移。
- 退出码非零**不算异常**：`symbolic-ref` 与 `rev-parse HEAD` 在 unborn 分支（仓库刚 `git init`、零提交）上非零退出 → `branch: None` / `head: null`，不是失败。
- stdout 一律 `String::from_utf8_lossy` 后 trim；stderr 只进日志，不进返回体。
- 任何一步失败都**降级不抛错**：返回 `ProbeOutcome { available: false, .. }`，绝不把错误冒到 RPC 之外的调用方（对齐 ADR 0018 D5）。

### 2.2 返回形状

```jsonc
// 可用
{ "available": true, "rootDir": "/abs/path", "branch": "main",
  "dirty": false, "dirtyCount": 0, "head": "01f014c…" }

// 不可用（三种降级共用形状）
{ "available": false, "rootDir": "/abs/path",
  "reason": "not_a_repository",
  "message": "该项目目录不是 git 仓库，worktree 隔离不可用" }
```

`reason` 枚举封闭三值：`git_not_installed` / `root_missing` / `not_a_repository`。`message` 是面向用户的中文文案，直接进视图卡片，**不做错误码翻译**。

### 2.3 缓存

- 模块级 `Mutex<HashMap<project_id, CachedProbe>>`，`CachedProbe { at: Instant, outcome: ProbeOutcome }`，TTL 30s。
- **不落库**：探测是派生态，真相源在仓库本身。
- 失效钩子 `invalidate(project_id)`，调用方三处：任何 worktree 原语执行后、`project/rebind-dir` 改根后、能力位启停后。进程重启自然失效。
- **测试敌意规避**：缓存只做薄包装，判定逻辑全在 `probe_parse.rs` 的纯函数里；单测直接调纯函数，不碰缓存。集成测试调原语前先 `invalidate`。

## 3. worktree 原语契约（ADR D3 / D9）

路径由内核生成，**调用方不能指定**：

```
<data_dir>/worktrees/<project-id>/wt-<n>     分支：apiarist/wt-<n>
```

`n` 的取法**必须查分支引用，不能查工作区列表**：

```bash
# 注意：模式必须带 glob 星号并整体加引号
git -C <root> for-each-ref --format='%(refname:short)' 'refs/heads/apiarist/wt-*'
```

三个实测坑（2026-12-07 在 git 2.53.0 上验过，照抄不要改）：

1. **字面量前缀匹配不到任何东西**：`for-each-ref … refs/heads/apiarist/wt-`（无星号）输出为空——`for-each-ref` 对不含 glob 的模式只按「完全相等或到斜杠为止的前缀」匹配，`refs/heads/apiarist/wt-1` 不满足。必须写 `'refs/heads/apiarist/wt-*'`。
2. **最大号必须按整数解析**：同时存在 `apiarist/wt-3` 与 `apiarist/wt-12` 时，字符串排序会给出 `wt-3` 为最大 → 算出 `wt-4`，与既有分支撞名。解析出数字后取 max。
3. **查 refs 而不是查工作区**：`remove` 保留分支（见下表），而 `git worktree list --porcelain` 只列**已检出**的工作区——已移除工作区的分支不在其中，用它算 `n` 会撞上「分支已存在」，`git worktree add -b` 直接失败。查 refs 不查库，符合 ADR D7。

| 原语 | 行为 | 拒绝条件 |
|---|---|---|
| `add` | `git worktree add -b apiarist/wt-<n> <path> HEAD`；随后 `invalidate` + 审计 `worktree.add` | 项目不可用（§2.2 三降级）；`n` 仍被占用则重试 max+1 一次（并发派发下的兜底） |
| `list` | `git worktree list --porcelain`，解析后按 `apiarist/wt-*` 过滤 | — |
| `remove` | `git worktree remove <path>`；分支保留（不 `-D`） | worktree 脏（有未提交改动）；分支未合并时**保留分支并提示**，不静默丢 |
| `merge` | **不执行**，只登记审批（§6） | — |

`merge` 的**执行**在审批批准后由 `apply.rs` 调用 `primitives::merge_exec`：cwd = 项目根、`git merge --no-ff <branch>` 固定 argv。

**命名校验函数**（`naming.rs`，供未来放开自定义名时复用）：拒绝绝对路径、盘符、`..`、控制字符；分支名额外过 `git check-ref-format --branch <name>`。口径注释指向 `capability/manifest.rs:208-231` 的 `is_relative_safe_path`。

## 4. RPC 逐方法契约

错误一律 `anyhow` 中文文案 → `error_frame(id, &e.to_string())`。**不引入 thiserror**（AGENTS.md §2）。入参出参字段一律 camelCase。新增方法同步登记 `docs/design/tech/03-protocol-api.md` §5（流程见 `docs/design/tech/02-code-structure.md` §7.1）。

### `worktree/probe`

入参 `{ "projectId": "p1" }`
出参 §2.2 形状。项目不存在 → `"项目不存在: p1"`；项目无 `root_dir` → `"该项目未配置根目录，无法探测 git"`。

### `worktree/list`

入参 `{ "projectId": "p1" }`
出参 `{ "worktrees": [ { "path": "/abs/…/wt-1", "branch": "apiarist/wt-1", "head": "abc1234", "dirty": true } ] }`
项目 git 不可用 → 返回**空数组 + 一条 `message`**，不报错（列表为空是合法状态）。

### `worktree/add`

入参 `{ "projectId": "p1", "taskId": "t9" }`（`taskId` 可选，只进审计 detail）
出参 `{ "worktree": {…}, "warnings": ["基线含 12 处未提交改动，任务看不到这些改动；合并时若与未提交改动重叠，git 会拒绝"] }`
`warnings` 仅在脏基线下非空（ADR D5）。审计 `worktree.add`，detail 含 `{taskId, path, branch, baseRef, dirtyBase, dirtyCount}`。

### `worktree/remove`

入参 `{ "projectId": "p1", "worktreePath": "/abs/…" }`
出参 `{ "ok": true, "branchKept": true, "message": "工作区已移除；分支 apiarist/wt-1 未合并，已保留" }`
worktree 脏 → 拒绝，文案「该 worktree 有未提交改动，请先处置后再移除」。路径不在内核生成范围（不在 `data_dir/worktrees/<projectId>/` 下）→ 拒绝，文案「只能移除内核创建的 worktree」。**这条校验必须做**：`worktreePath` 是外部入参，是本能力唯一的越权面。

### `worktree/merge`

入参 `{ "projectId": "p1", "worktreePath": "/abs/…" }`
出参 `{ "ok": true, "pending": true, "item": {…收件箱条目…} }`——**只登记不执行**，形状对齐 `project/archive`（`endpoint/dispatch/project_lifecycle.rs:186`，该处注释即「破坏性动作走『申请 → 批准 → 执行』：此处只登记，不归档」）。同一 worktree 已有待决申请时复用条目（`find_pending`），文案「已有待批准的合并申请」。

### 4.1 必须同步的接线点：域刷新区登记

`endpoint/frames.rs:22` 的 `domain_area_for_method` 把状态变更方法映射成视图刷新区域，`ui/app/doc_view_state.rs:278-280` 再按区域名调刷新函数。新增方法**必须**在这里登记，否则审批卡不会出现：

```rust
"worktree/merge" => Some("inbox"),     // 登记的是收件箱条目，刷新面就是 inbox
```

- `worktree/merge` → `Some("inbox")`：`doc_view_state.rs:278` 已有 `"inbox" => refresh_inbox`，**视图侧零改动**。
- `worktree/add` / `worktree/remove` / `worktree/probe` / `worktree/list` → **不登记**（一期没有活数据视图可刷；probe/list 是读方法，add/remove 把新状态放在自己的返回体里）。
- `endpoint/tests.rs:10` 的 `domain_area_covers_mutations_only` 是逐条点检、不是全量枚举，新增一条断言即可，不会牵动既有断言。

## 5. 模型工具面契约（ADR D8）

新建 `crates/apiarist-core/src/tools/worktree.rs`。注册两处：`tools/mod.rs:147` 的 `definitions()` 内 `defs.extend(worktree::definitions())`（参照 :239-240 的 orch / web），执行分支插在 :258 的 `match name` 之前。

| 工具 | 参数 | 返回 | 授权 |
|---|---|---|---|
| `worktree_status` | `{}` | 活跃 worktree 列表 JSON（projectId 从会话绑定项目取） | 免（只读） |
| `worktree_request_merge` | `{ "worktreePath": "…" }` | 收件箱条目 JSON | 免（只登记，执行权在人工批准） |

**免 `Need::Exec` 的三点论证必须写进工具 description**（ADR D8）：固定 argv 无注入面 / 唯一副作用不执行动作 / 与 `orch_create` 免确认先例同构。

**worker 侧过滤**：`worker/loop_chat/mod.rs` 的工具过滤处把 `worktree_request_merge` 排除；`worktree_status` 保留给 worker 只读。理由：执行者不能自己批自己的改动。

**不提供的工具**：`worktree_exec`、`git`、任意命令执行。模型要跑 git 命令只能走 `run_script`，那条路照旧受 `Need::Exec` 门控——本能力不新开旁路。

## 6. 审批接线（ADR D6）：三处扩展，精确位置

| # | 文件 | 改动 |
|---|---|---|
| 1 | `approval/consts.rs:4` | `SUPPORTED_ACTIONS: [&str; 5]` → `[&str; 6]`，加 `"worktree.merge"` |
| 2 | `approval/item_resolution.rs:20-29` | `target_id_of` 的 match 加 `"worktree.merge" => "worktreePath"` |
| 3 | `approval/apply.rs:25` | match 加分支 → 调 `worktree::merge_request::execute_merge(store, target, author)` |

申请登记在 `worktree/merge_request.rs`，仿 `approval/requests.rs`：`payload = {action:"worktree.merge", projectId, worktreePath, branch, warnings:[…]}`，`source = "worktree.merge"`，`find_pending` 去重。

**冲突不抛错**：按 `apply.rs` 既有口径回 `{ok:false, error:"合并冲突：<文件列表>"}`，worktree 与分支原样保留。被拒则一切原状、可再申请。

超时排序：本通道走收件箱**异步**裁定，不经过 `permission::ask` 的 300s 等待，不触碰 AGENTS.md §4 的超时排序约束。

## 7. 能力位 manifest 全文（ADR D1 / §能力位）

**先记住一条硬限制**：`ui/app/contributed_views.rs:27-99` 的 `render_contributed_views` 只把 manifest 里的 `content` 与 `items` 原样渲染成只读卡片——不执行脚本、不提供可点击动作、**渲染时不发 RPC**。所以 items 只能是恒定说明文案，**不能**写「当前分支 / 活跃 worktree 数 / 待批合并数」这类会变的值。活数据走 §4 的 RPC、§5 的模型工具、以及待批合并的收件箱卡片。

```jsonc
{
  "slug": "worktree",
  "title": "worktree 隔离",
  "description": "探测项目 git 可用性，为并发 agent 任务提供独立工作区；合并需人工批准",
  "commands": [
    { "slug": "worktree-overview",
      "title": "worktree 隔离状态",
      "description": "查看当前项目的 git 可用性与活跃 worktree",
      "risk": "low",
      "effect": "none",
      "prompt": "先用 worktree_status 看当前活跃工作区，再决定是否为本次任务新开一个。不要手工执行 git 命令；合并必须经用户批准。" }
  ],
  "views": [
    { "slot": "governance-drawer",
      "view": "worktree-isolation",
      "title": "worktree 隔离",
      "content": "并发 agent 任务各自在独立工作区改代码，互不覆盖；改动以分支形式存在，合并回主线需人工批准。",
      "items": [
        "工作区路径由内核生成，位于内核数据目录，不写入你的项目目录",
        "查看现状：调用 worktree_status，或 worktree/probe RPC",
        "发起合并：worktree/merge，只登记申请，批准后才执行",
        "合并冲突不会自动化解，需人工处置",
        "移除工作区不会删除分支，未合并的分支一律保留"
      ] }
  ]
}
```

`slot` 必须是 `capability/consts.rs:3-8` 的 `VIEW_SLOTS` 四值之一；`effect` 必须是 `capability/consts.rs:19-24` 的 `COMMAND_EFFECTS` 三值之一；`content` ≤ 4000 字符、`items` ≤ 20 条且每条 ≤ 200 字符（`capability/consts.rs:11-17`）。登记与装配两处校验（`capability/manifest.rs:8-68` 与 `:92-205`）共用同一套规则。

注册代码逐字仿 `endpoint/intent/asset.rs:86-122`（`register_worktree` + `ensure_worktree_capability`），启动接线加在 `server/mod.rs:99-110` 之后第四个：

```rust
crate::worktree::ensure_worktree_capability(&store)
    .ignore_with_log("worktree 能力位注册失败");
```

**项目未启用 git 时**：能力位保持 `enabled` / `status='valid'`（静态卡片文案不受影响），`worktree/*` RPC 返回统一中文错误。不在能力中心显示为失败。

## 8. 审计事件清单（ADR D7）

| 事件 | 触发 | detail 必含 |
|---|---|---|
| `worktree.add` | 原语 add 成功 | `taskId?` `path` `branch` `baseRef` `dirtyBase` `dirtyCount` |
| `worktree.remove` | 原语 remove 成功 | `path` `branch` `branchKept` |
| `worktree.merge.request` | 登记审批 | `projectId` `worktreePath` `branch` `itemId` |
| `worktree.merge.approved` | apply 执行合并成功 | 同上 + `mergeCommit` |
| `worktree.merge.denied` | 收件箱裁定为拒 | 同上 |
| `worktree.merge.conflict` | apply 执行遇冲突 | 同上 + `conflictedFiles` |

`worktree/probe` **不审计**（只读、高频、且结果在缓存里）；降级只在 stderr logger 里 warn 一条。审计仅追加，不得更新或删除（仓内硬约束）。

## 9. 测试策略

- **单测**（`worktree/tests/`）：
  - `parse.rs`：`git worktree list --porcelain` / `status --porcelain` / `symbolic-ref` 输出的解析，**字符串 fixture，不调真 git**；覆盖空输出、unborn 分支、detached HEAD、带空格路径。
  - `naming.rs`：绝对路径 / 盘符 / `..` / 控制字符 / 非法 ref 全部拒绝（抄 `capability/manifest.rs` 的测试口径）；`n` 的解析必须覆盖 §3 的三个坑——空列表取 1、`wt-3` 与 `wt-12` 并存时取 **13**（不是 4）、模式串带不带 glob 的差别。
  - `probe.rs`：三种降级分支 + 缓存 TTL 与失效钩子。
  - manifest 常量过 `validate_manifest`。
- **集成**（`crates/apiarist-core/tests/`）：TempDir 现场 `git init` + 固定 argv 提交，**不放二进制 fixture**（随 git 版本漂移，且本仓无 LFS 惯例）。git 缺失时逐条早退为 `Ok` + log，**不用 `#[ignore]`**（ignored 有基线计数负担）。覆盖：add/list/remove、merge 成功、merge 冲突回显、审批端到端（request → `inbox/decide` approve → apply 执行）、`worktree/remove` 的路径越权拒绝。
- **UI**（`apiarist-view`）：走 `crates/apiarist-view/src/ui/tests_harness/` 假内核，让 `capability/contributions` 回本能力的 manifest，验 governance-drawer 插槽能渲染出静态卡片（标题 + 正文 + 5 条 items）。**三种降级文案是 RPC 出参，在集成测试里断言，不进 UI 场景**——卡片本来就不显示状态（§7）。
  - 卡片自带 `.debug_selector()`（`contributed_views.rs:38`，格式 `plugin-view-<slot>-<capId>-<view>`），属于**动态键** selector：按 `ui/test_selectors.rs:29-33` 的既有先例，在那段注释里登记一行即可，**不加常量**（常量表只放固定键，且禁用中文文案）。
  - 落地后跑 `bash scripts/ui_test_inventory.sh --gate`。
- 基线只增不减（现行数以 AGENTS.md §3 为准，不要往规范里抄数字），计数以 `cargo test --workspace` 为准（**不要**用 `grep -c "#\[test\]"`，本仓还有 `#[gpui::test]`）。

## 10. 分波表与派发性

| 波 | 内容 | 可独立验证 | 派发性 |
|---|---|---|---|
| W1 | `worktree/types.rs` + `probe_parse.rs` + `tests/parse.rs` | `cargo check -p apiarist-core` + 单测 | 可派发 |
| W2 | `probe.rs` + `naming.rs` + `tests/naming.rs` | 同上 | 可派发 |
| W3 | `primitives.rs` + `tests/primitives_git.rs`（不接 RPC） | 同上 | 可派发 |
| W4 | `endpoint/dispatch/worktree.rs` + `dispatch/mod.rs` 挂载 + `endpoint/frames.rs:22` 域刷新区登记（§4.1）+ 03-protocol-api.md §5 | `cargo check` + RPC 集成测试 | **禁止派发**（新增 RPC 语义） |
| W5 | 审批三处扩展 + `merge_request.rs` + 端到端集成测试 | `cargo test --workspace` | **禁止派发**（裁定语义） |
| W6 | `asset.rs` + `manifest.rs` + server 接线 + governance-drawer 卡片 | 五条门禁 + UI 场景 | 可派发 |
| W7 | `tools/worktree.rs` + worker 工具过滤 + 无头 UI 场景 | 五条门禁 + UI 场景 | 可派发 |

每波独立 `cargo check -p apiarist-core` 可过、五条门禁全绿再进下一波。

**禁止派发本地模型的两波（W4 / W5）理由**：改 RPC 语义与裁定语义都不适合派发——仓内已有教训「纯删除型 / 语义型代码任务不适合派发，逐字匹配的锚点校验极易因微小差异导致整卡作废」。

## 11. 不做清单

- **不做**编排器按 scope 自动隔离（任务执行前自动建 worktree、改 `worker/command.rs::workdir()`）——那是另一条裁定，ADR 0019 §3 已明确列为范围外。
- **不新增**数据库表与迁移（ADR D7）；当前 `SCHEMA_VERSION = 25` 保持不变。
- **不引入** git 库依赖（无 `git2`）、不引入 shell。
- **不提供**自动回收 / 过期清理：未合并的 worktree 里可能有未提交的工作，`worktree/remove` 是唯一出口。
- **不改**隔离层任何一行（`gate_fs` / `is_other_session` / `write_intents` / `Sandbox`）——这是 D3 落位选择换来的核心收益，改了就白选。
- **不给**能力位加 `kind='skill'` 形态（会凭空塞斜杠命令，ADR 0018 D1 同因）。