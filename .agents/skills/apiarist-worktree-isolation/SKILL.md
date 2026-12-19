---
name: apiarist-worktree-isolation
description: apiarist 仓多 agent / 多任务卡并发执行时的 git 分支 + worktree 隔离操作手册。当要并发派发任务卡、给任务开独立分支与 worktree、把主线同步进任务分支、合并任务分支回主线、冲突回退、回收槽位或清理分支、判断 push/PR 归谁时使用。单卡串行且不写源码的调研不需要本 skill。
---

# apiarist 并发任务的 git 分支与 worktree 隔离

先读仓根 `AGENTS.md`（Rust 红线与门禁五条仍以它和 `rust-best-practices` skill 为准，本 skill
只覆盖「分支怎么开、代码写到哪个目录、怎么同步、怎么合、怎么清」）。裁定依据与失败矩阵见
`docs/design/git-worktree-isolation-spec.md`（v2），本文件是**可照抄的操作步骤**。

**关联读取（按需加载，别只读本文件）**：

- 分支模型细节（命名、基线、同步、集成顺序、冲突裁定、推送/PR 边界）：
  `references/branch-model.md`
- Windows 主机（PowerShell / Git Bash）等价命令：`references/windows-commands.md`
- 任务卡协议与并行 / 串行纪律：`docs/integration/README.md` §4 +
  `docs/integration/manifest.json` 的 `task_card.parallel_discipline`（冲突组分波、
  执行→反审串行接力、不跨模型并发大批量）。
- 本 skill 只管**开发工作流层**隔离（`<repo>/.worktrees/`，编排者手工合并）；
  **产品运行时层**的 worktree（`<data_dir>/worktrees/<projectId>/`，`worktree/*` RPC +
  收件箱审批合并）是另一套，见 `docs/integration/README.md` §3 与
  `docs/design/worktree-collab-spec.md`——两层路径与裁定通道全部不同，别引错依据。
- 并发上限要交叉看 `docs/decisions/0035-local-model-fleet-wave-concurrency.md`：
  本地模型 fleet 同模型最多 8 并发、apiarist 单 scope 最多 5 卡；worktree 槽位数是另一条上限，
  **有效并发 = min(模型并发上限, 槽位数, 本波卡数)**。

以下命令以 bash 写法给出（POSIX / Git Bash）；Windows PowerShell 等价命令见
`references/windows-commands.md`。`python3` 在 Windows 主机上用 `python`。

## 三条不变量（先记）

1. **一任务、一分支、一槽位、一 agent**：分支名 `agent/<任务号>`（如 `agent/J45`、`agent/V2-01`），
   一任务一分支，不复用、不重命名；同一分支同一时刻只能被一个 worktree 检出（git 硬限制）。
   历史 `refactor/*` 分支只作存量保留，不再新建。
2. **主线只在合并时被编排者改写**：波次期间主线工作区冻结，worker 只在自己的
   `.worktrees/wt-N` 里写；合并、删分支、清理槽位只属编排者。
3. **远端操作只由人执行**：worker 一律禁止 `git push` / `--force`；人可以 push 任务分支开 PR，
   agent 可协助准备 PR 标题、描述、变更摘要与自测清单。

## 何时用 / 何时不用

| 场景 | 用不用 |
|---|---|
| 同一波要并发跑 ≥2 张任务卡 | **用** |
| 一个 agent 要改代码，另一个 agent 同时在看同一批文件 | **用** |
| 单卡但需要开任务分支、同步主线、合并或清理分支 | 用（分支模型部分） |
| 单卡串行派发，主线本来就有别人的改动在跑 | 不用，走 `run_card.py` 原流程 |
| 纯文档 / 纯调研，不写源码 | 不用 |

## 流程总览（不可跳步）

```
S0 前置检查 → S1 认领槽位 → S2 取基线建 worktree → S3 worktree 内做卡
→ S4 worktree 内跑门禁 → S5 提交任务分支 → S6 编排者合并 → S7 回收槽位 / 清分支
```

S0/S6/S7 是**编排者**（主线）的活；S1–S5 是**任务执行者**（worker / 模型）的活。
worker 不得越界做编排者的活。

## S0 前置检查（编排者，波次开始前一次）

```bash
REPO=<repo-root>
grep -qE '^\.worktrees/$'    "$REPO/.gitignore" || echo "缺 .worktrees/"
grep -qE '^\.cargo-target/$' "$REPO/.gitignore" || echo "缺 .cargo-target/"
git -C "$REPO" worktree list --porcelain
git -C "$REPO" config --get core.hooksPath          # 期望 .githooks
git -C "$REPO" fetch origin
git -C "$REPO" symbolic-ref --short HEAD            # 主线当前分支名，记台账
git -C "$REPO" status --short                       # 主线须干净，或 S2 走路径 B
git -C "$REPO" rev-list --left-right --count HEAD...@{u}   # 有上游时看落后/领先
```

- `.gitignore` 缺就补这两行，**并且必须早于第一个 worktree 存在**——否则下一步的脏快照会把
  整个 `.worktrees/` 当普通文件吸进去，之后每个 worktree 都带一份死副本。
- **远端已存在（origin）**：`git fetch origin` 后确认主线没有落后 `origin/main`
  （落后先 `--ff-only` 快进对齐；分叉则停，先由人处理）；本地领先属未推送提交，记台账即可。
- **容量现场探测，不抄历史数字**（不同机器差异大；命令见 `references/windows-commands.md`）。
  默认槽位上限 3；要提上限按实测：N ≤ min(⌊逻辑核/2⌋, ⌊可用内存 GB / 4⌋, ⌊磁盘空闲 GB / 12⌋)，
  且不超过编排并发上限。

## S1 认领槽位

`git worktree list --porcelain` 输出（空行分段，每段有 `worktree <path>` 和
`branch refs/heads/<name>`，第一条恒为主线），取 1..N 中第一个没出现的 N（默认 N=3）。
全占 → **排队等待**。不得抢占、不得复用他人槽位、不得 `rm -rf` 别人的目录。

## S2 取基线、建 worktree

```bash
BASE=$(git -C "$REPO" rev-parse HEAD)
git -C "$REPO" worktree add -b agent/J45 "$REPO/.worktrees/wt-1" "$BASE"
mkdir -p "$REPO/.cargo-target/wt-1"
```

**基线怎么取（二选一，不得骑墙）**：

- 路径 A（推荐）：主线 `git status --short` 为空，`$BASE` 就是主线当前 HEAD
  （主线分支名与 `$BASE` 一起记台账；不要假设主线一定是 `main`）。
  不为空就先 `git add -A && git commit -m "wip: W28 基线"` 再取 HEAD。
- 路径 B（主线不允许提交）：用临时 index 生成脏快照，**对主线零副作用**：

  ```bash
  IDX=$(mktemp -u "${TMPDIR:-/tmp}/apiarist-base-index.XXXXXX")
  GIT_INDEX_FILE="$IDX" git -C "$REPO" read-tree HEAD
  GIT_INDEX_FILE="$IDX" git -C "$REPO" add -A
  TREE=$(GIT_INDEX_FILE="$IDX" git -C "$REPO" write-tree)
  BASE=$(git -C "$REPO" commit-tree "$TREE" -p HEAD -m "snapshot: W28 基线")
  rm -f "$IDX"; echo "$BASE"
  ```

  走路径 B 时**主线必须冻结**（波次期间谁都不许在主线手改代码），且台账要记死 `$BASE`
  ——它是游离 commit，任务分支删光后会被 gc 回收。

**脏工作区与并发隔离互斥**：主线既脏又不肯收敛，就别开第二个槽位，退回单卡串行。

## S3 在 worktree 内做卡

```bash
cd "$REPO/.worktrees/wt-1"
git symbolic-ref --short HEAD                        # 必须是 agent/<任务号>
export CARGO_TARGET_DIR="$REPO/.cargo-target/wt-1"   # 任何 cargo 命令之前必须 export
python3 scripts/run_card.py --card J45               # 预算固定 32768，不要覆盖 APIARIST_CARD_MAX_TOKENS
```

- 别的槽位路径不读不写；不得 `git checkout` 别的分支；不得在主工作区改文件或切分支。
- `run_card.py` **不用改**：它的 `ROOT` 由 `__file__` 解析，在 worktree 里跑就指向 worktree 根，
  读源码、贴补丁、快照回滚、`cargo check -p`、`git diff --stat` 全部落在 worktree 内。
- 任务卡 JSON 是**基线的一部分**，派发前必须已经在 `$BASE` 里。锚点失效时重算窗口 →
  提交进新基线 → 重派，**不要在 worktree 里手改卡片**。
- `files_allow` 白名单照旧生效。worktree 管「任务之间不互踩」，白名单管「不许越界改无关文件」，
  两道闸各管一件事，谁也不能替谁。

## S4 在 worktree 内跑门禁五条

```bash
cd "$REPO/.worktrees/wt-1"
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
bash scripts/check_rs_lines.sh
python3 scripts/unwrap_scan.py --gate
```

三条自研脚本都按自身位置定位仓库根，在 worktree 内跑自动作用域正确，不用传参。
**别指望 pre-commit 替你跑**：钩子只在 `git commit` 时触发。
2026-12-09 口径（AGENTS.md §1）：单卡迭代期只跑定向检查（模块级
`cargo test -p <crate> --lib <路径>`、fmt/clippy 限受影响 crate），S4 五条全量在提交
收口时跑一次；全量回归在每个编排批次最后一个任务结束后统一跑一次，别每改一点跑全量。

## S5 提交任务分支

```bash
git -C "$REPO/.worktrees/wt-1" add -A
git -C "$REPO/.worktrees/wt-1" commit -m "feat(scope): J45 <一句话>"
```

`core.hooksPath` 是仓库级共享配置，钩子在 worktree 里照常生效。**不得 `--no-verify`**。
没提交就不算交付，不要依赖未提交的工作区状态往下走。

## S6 编排者合并（只在主线做）

```bash
# 1) 远端对齐（只允许快进；分叉则停）
git -C "$REPO" fetch origin
git -C "$REPO" merge --ff-only origin/main            # 仅在主线落后时执行
# 2) 主线在任务期间前进过：在任务 worktree 内把最新主线合进来，解冲突并重跑该卡检查
git -C "$REPO/.worktrees/wt-1" merge main
# 3) 合并任务分支（一次只合一个，按依赖顺序）
PRE=$(git -C "$REPO" rev-parse HEAD)                  # 记进台账，整波回滚用
git -C "$REPO" merge --no-ff agent/J45 -m "merge: J45 (W28)"
```

- 合并后主线立刻重跑 S4 五条；整波最后一个任务合并后再跑一次 `cargo test --workspace` 全量回归。
- **不 rebase 修改任务分支再合**（破坏可追溯性，还会逼出 force-push）。
- 冲突了就这样：

```bash
git -C "$REPO" merge --abort       # 任务分支原封不动
```

  然后编排者人工裁定：在任务 worktree 里把最新主线合进 `agent/<任务号>`、解冲突、重跑 S4，
  再由编排者合回主线，**并把这两个任务回写进冲突组表**
  （`docs/design/session-tab-fix-plan-for-local-model.md` §3）。禁止 `-X ours` / `-X theirs`——
  那只是把静默互踩换成静默丢改动。细节见 `references/branch-model.md`。
- **push / PR**：由人执行 push（任务分支或主线）；agent 可协助准备 PR 标题、描述、
  `git diff --stat main...agent/<任务号>` 摘要与自测清单，**不得自行 push**。

## S7 回收槽位与清理分支

任务合并后先删已合并分支，再复用槽位（保住 target 缓存）：

```bash
git -C "$REPO" branch -d agent/J45        # 未合并会拒绝 → 保留，绝不升级成 -D
WT="$REPO/.worktrees/wt-1"
test -z "$(git -C "$WT" status --porcelain)" || echo "槽位脏，先收尾"
git -C "$WT" switch --detach "$(git -C "$REPO" rev-parse HEAD)"
git -C "$WT" switch -c agent/J46
git -C "$WT" clean -xfd            # target 已外置，删不到构建产物
```

波次结束时彻底回收（编排者）：

```bash
git -C "$REPO" worktree remove "$REPO/.worktrees/wt-1"
git -C "$REPO" branch -d agent/J45     # 未合并时 git 会拒绝
git -C "$REPO" worktree prune
```

遗留分支（历史 `refactor/*` 或已合并未删的）只由人确认后清理：先用
`git -C "$REPO" branch --merged` 列候选，人工逐条核对后 `branch -d`，不得批量 `-D`。

## 红线（worker 一律禁止）

对象库、config、stash ref、worktree 注册表都是所有 worktree 共享的，以下都是**全仓级操作**：

- `git stash` / `git stash pop` —— stash ref 共享，两个槽位同时 stash 会互相吞改动；
  用任务分支上的 WIP commit 代替
- `git gc` / `git repack` / `git prune`
- `git worktree prune`、`git worktree remove --force <他人槽位>`
- `git branch -D <非本任务分支>`、`git branch -m`（一任务一分支，不复用不重命名）
- `git push` / `git push --force`（由人操作；agent 只可协助准备 PR 内容）
- `git rebase` 改写已推送或共享的分支
- 直接改 `.git/` 下任何文件
- **在主线工作区 `<repo-root>` 直接改代码 / 切分支 / 建分支**（波次期间主线冻结）
- 共享 `CARGO_TARGET_DIR` —— cargo 的构建锁在跑测试之前就释放了，两个槽位会同路径覆盖测试二进制，
  产出无法归因的假红/假绿
- `git commit --no-verify`

## 交付前自查

| 项 | 判定 |
|---|---|
| 每个任务只在自己的 `.worktrees/wt-N` 里写了文件 | 是 / 否 |
| 分支名是 `agent/<任务号>`，一任务一分支、未复用未改名 | 是 / 否 |
| 基线取自主线 HEAD，主线分支名 / `$BASE` 已记台账，远端关系已核对 | 是 / 否 |
| 每条 cargo 命令都带了本槽位的 `CARGO_TARGET_DIR` | 是 / 否 |
| S4 五条门禁在 worktree 内全绿 | 是 / 否（附输出尾行） |
| 任务分支由编排者 `merge --no-ff` 回主线，合并后主线门禁重跑 | 是 / 否 |
| 已合并任务分支已 `branch -d`，未合并分支保留 | 是 / 否 |
| 全程零 `git stash`、零 `--no-verify`、零主线直改、零 agent push | 是 / 否 |
| 台账记了 `$BASE` / `$PRE` / 分支名 / 槽位 / 结论 | 是 / 否 |
| 发生过合并冲突的，已回写冲突组表 | 是 / 否 / 无冲突 |