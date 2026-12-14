---
name: apiarist-worktree-isolation
description: apiarist 仓多 agent / 多任务卡并发执行时的 git worktree 隔离操作手册。当要并发派发任务卡、给一个任务开独立工作区、避免多个 agent 互相踩文件、合并任务分支回主线、回收槽位时使用。单卡串行派发不需要本 skill。
---

# apiarist 并发任务的 worktree 隔离

先读仓根 `AGENTS.md`（Rust 红线与门禁五条仍以它和 `rust-best-practices` skill 为准，本 skill
只覆盖「代码写到哪个目录、分支怎么开怎么合」）。裁定依据与失败矩阵见
`docs/design/git-worktree-isolation-spec.md`，本文件是**可照抄的操作步骤**。

**关联读取（服务前按需加载，别只读本文件）**：

- 任务卡协议与并行 / 串行纪律：`docs/integration/README.md` §4 +
  `docs/integration/manifest.json` 的 `task_card.parallel_discipline`（冲突组分波、
  执行→反审串行接力、不跨模型并发大批量）。
- 本 skill 只管**开发工作流层**隔离（`<repo>/.worktrees/`，编排者手工合并）；
  **产品运行时层**的 worktree（`<data_dir>/worktrees/<projectId>/`，`worktree/*` RPC +
  收件箱审批合并）是另一套，见 `docs/integration/README.md` §3 与
  `docs/design/worktree-collab-spec.md`——两层路径与裁定通道全部不同，别引错依据。

## 何时用 / 何时不用

| 场景 | 用不用 |
|---|---|
| 同一波要并发跑 ≥2 张任务卡 | **用** |
| 一个 agent 要改代码，另一个 agent 同时在看同一批文件 | **用** |
| 单卡串行派发，主线本来就有别人的改动在跑 | 不用，走 `run_card.py` 原流程 |
| 纯文档 / 纯调研，不写源码 | 不用 |

## 流程总览（不可跳步）

```
S0 前置检查 → S1 认领槽位 → S2 取基线建 worktree → S3 worktree 内做卡
→ S4 worktree 内跑门禁 → S5 提交任务分支 → S6 编排者合并 → S7 回收/复用槽位
```

S0/S6/S7 是**编排者**（主线）的活；S1–S5 是**任务执行者**（worker / 模型）的活。
worker 不得越界做编排者的活。

## S0 前置检查

```bash
REPO=<repo-root>
grep -qE '^\.worktrees/$'    "$REPO/.gitignore" || echo "缺 .worktrees/"
grep -qE '^\.cargo-target/$' "$REPO/.gitignore" || echo "缺 .cargo-target/"
git -C "$REPO" worktree list --porcelain
```

`.gitignore` 缺就补这两行，**并且必须早于第一个 worktree 存在**——否则下一步的脏快照会把
整个 `.worktrees/` 当普通文件吸进去，之后每个 worktree 都带一份死副本。

## S1 认领槽位

看 `git worktree list --porcelain` 输出（空行分段，每段有 `worktree <path>` 和
`branch refs/heads/<name>`，第一条恒为主线），取 1..3 中第一个没出现的 N。

三个全占 → **排队等待**。不得抢占、不得复用他人槽位、不得 `rm -rf` 别人的目录。

## S2 取基线、建 worktree

```bash
BASE=$(git -C "$REPO" rev-parse HEAD)
git -C "$REPO" worktree add -b agent/J45 "$REPO/.worktrees/wt-1" "$BASE"
mkdir -p "$REPO/.cargo-target/wt-1"
```

**基线怎么取（二选一，不得骑墙）**：

- 路径 A（推荐）：主线 `git status --short` 为空，`$BASE` 就是 HEAD。不为空就先
  `git add -A && git commit -m "wip: W28 基线"` 再取 HEAD。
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
export CARGO_TARGET_DIR="$REPO/.cargo-target/wt-1"   # 任何 cargo 命令之前必须 export
APIARIST_CARD_MAX_TOKENS=6000 python3 scripts/run_card.py --card J45
```

`run_card.py` **不用改**：它的 `ROOT` 由 `__file__` 解析，在 worktree 里跑就指向 worktree 根，
读源码、贴补丁、快照回滚、`cargo check -p`、`git diff --stat` 全部落在 worktree 内。

两条容易忘的约束：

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

## S6 编排者合并（只在主线做）

```bash
PRE=$(git -C "$REPO" rev-parse HEAD)      # 记进台账，整波回滚用
git -C "$REPO" merge --no-ff agent/J45 -m "merge: J45 (W28)"
```

合并后主线立刻重跑 S4 五条。

冲突了就这样：

```bash
git -C "$REPO" merge --abort       # 任务分支原封不动
```

然后人工裁定，**并把这两个任务回写进冲突组表**
（`docs/design/session-tab-fix-plan-for-local-model.md` §3）。禁止 `-X ours` / `-X theirs`——
那只是把静默互踩换成静默丢改动。

## S7 回收与复用槽位

任务合并（或明确弃用）后，槽位留给下一个任务，保住 target 缓存：

```bash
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

`branch -d` 被拒绝就说明该任务没合并 → 留着分支，**不得升级成 `-D`**。

## 红线（worker 一律禁止）

对象库、config、stash ref、worktree 注册表都是所有 worktree 共享的，以下都是**全仓级操作**：

- `git stash` / `git stash pop` —— stash ref 共享，两个槽位同时 stash 会互相吞改动
- `git gc` / `git repack` / `git prune`
- `git worktree prune`、`git worktree remove --force <他人槽位>`
- `git branch -D <非本任务分支>`
- `git push`（本仓无远端；加了远端后此条更严）
- 直接改 `.git/` 下任何文件
- **在主线工作区 `<repo-root>` 直接改代码**（波次期间主线冻结）
- 共享 `CARGO_TARGET_DIR` —— cargo 的构建锁在跑测试之前就释放了，两个槽位会同路径覆盖测试二进制，
  产出无法归因的假红/假绿

## 交付前自查

| 项 | 判定 |
|---|---|
| 每个任务只在自己的 `.worktrees/wt-N` 里写了文件 | 是 / 否 |
| 每条 cargo 命令都带了本槽位的 `CARGO_TARGET_DIR` | 是 / 否 |
| S4 五条门禁在 worktree 内全绿 | 是 / 否（附输出尾行） |
| 任务分支由编排者 `merge --no-ff` 回主线，合并后主线门禁重跑 | 是 / 否 |
| 台账记了 `$BASE` / `$PRE` / 分支名 / 槽位 / 结论 | 是 / 否 |
| 零 `git stash`、零 `--no-verify`、零主线直改 | 是 / 否 |
| 发生过合并冲突的，已回写冲突组表 | 是 / 否 / 无冲突 |