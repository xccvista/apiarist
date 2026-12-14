# 并发任务的 git worktree 隔离规范

> 状态：DESIGN（2026-12-07 落盘，尚未派发执行）
> 适用范围：**多个 agent / 本地模型任务卡并发执行时的代码写入隔离**。
> 不适用范围：产品内的编排调度（`crates/apiarist-core/src/orchestrator/`、`endpoint/dispatch/`）——
> 那是 apiarist 的功能，与本规范无调用关系，术语不得混用。
> 配套操作手册：`.trae/skills/apiarist-worktree-isolation/SKILL.md`（本文给依据与裁定，skill 给步骤）。

## 0. 问题：冲突是怎么发生的

当前派发机制（`scripts/run_card.py`）把模型回的 SEARCH/REPLACE 块**直接写进主线工作区**：

- `ROOT = Path(__file__).resolve().parent.parent`（[run_card.py:28](../../scripts/run_card.py)）恒等于主线仓库根；
- `apply_blocks()` 按 `files_allow` 白名单落盘（[run_card.py:241-267](../../scripts/run_card.py)）；
- 失败回滚靠 `target/cards/backup/` 快照而不是 `git checkout --`（[run_card.py:58-95](../../scripts/run_card.py)），
  因为本仓工作区常年脏，checkout 会抹掉未提交成果（事故记录见
  [session-tab-fix-plan-for-local-model.md §17.3](session-tab-fix-plan-for-local-model.md)）。

于是「两个任务不互相踩」只能靠**人工排波**：冲突组表 G1–G11
（[session-tab-fix-plan §3](session-tab-fix-plan-for-local-model.md)）+「同波跨组、每波 ≤4 卡」（§4）。
这套机制有三个结构性弱点：

| # | 弱点 | 后果 |
|---|---|---|
| 1 | 冲突组表是**人工维护的文件清单**，不是机制 | 漏登一个共享文件（`mod.rs`、`Cargo.toml`、`test_selectors.rs`）就静默互踩 |
| 2 | 冲突在**写入瞬间**发生，没有归因点 | 事后看到坏文件，分不清是哪个任务写的；只能整波回滚 |
| 3 | 回滚粒度是**单卡文件快照**，不是提交 | 快照还原只能回到「跑卡前」，回不到「波次开始前」 |

git worktree 把这三点全部换掉：任务之间**物理上写到不同目录**，冲突从「写入时的静默破坏」
降级为「合并时的显式事件」，且每个任务是一个可独立回滚的提交。

## 1. 事实基线（本机 2026-12-07 实测，git 2.53.0）

写进规范的每条机制都在本机验证过，不是文档推演：

| # | 事实 | 验证命令 | 对规范的意义 |
|---|---|---|---|
| F1 | 同一分支不能被两个 worktree 同时检出 | `git worktree add tmp/x probe/a` → `fatal: 'probe/a' is already used by worktree at '...'` | 一任务一分支是 git 硬限制，不是保守设计 |
| F2 | `core.hooksPath` 是**仓库级共享配置** | `git -C tmp/wt-probe config --get core.hooksPath` → `.githooks` | 门禁钩子在 worktree 里照样生效，无需重装 |
| F3 | `git stash create` 能在脏树上产出快照 commit | 返回 `9905bae9…` | 脏基线有解（但见 §5 硬裁定） |
| F4 | 临时 index 快照能收全「已跟踪改动 + 未跟踪新文件」 | `write-tree` 得 1101 文件 vs HEAD 952；主 `git status` 仍 256 条不变 | 路径 B 可行且对主线零副作用 |
| F5 | 三条自研门禁脚本都以**自身位置**定位仓库根 | `check_rs_lines.sh:8` `cd "$(dirname "$0")/.."`、`unwrap_scan.py:30` `Path(__file__).resolve().parent.parent`、`ui_test_inventory.sh:11` 同 | 在 worktree 内跑即自动作用域正确，无需传参 |
| F6 | `pre-commit` 首行 `cd "$(git rev-parse --show-toplevel)"` | [.githooks/pre-commit](../../.githooks/pre-commit) | worktree 内提交时门禁跑在 worktree 根 |
| F7 | 本仓**无远端** | `git remote -v` 为空 | 不存在 push/pull 同步问题；一旦加了远端，§7 红线升级 |
| F8 | `target/` 9.8G、可用 325G、8 核 / 14G 内存 | `du -sh`、`df -h`、`nproc` | 槽位上限 3；构建产物必须外置（§6） |

## 2. 不变量

违反任意一条即停止派发，先修状态。

| # | 不变量 |
|---|---|
| I1 | 一个任务分支同一时刻只挂在一个槽位上；一个槽位同一时刻只跑一个任务 |
| I2 | 任务的所有源码写入只发生在自己的 worktree 内；主线工作区在波次期间**冻结** |
| I3 | 每个槽位有独立的 `CARGO_TARGET_DIR`，绝不共享（理由见 §6） |
| I4 | 任务分支只能由**编排者**在主线合并；worker 不得合并、不得推、不得删他人分支 |
| I5 | 全仓级操作（`gc` / `prune` / `stash` / `worktree remove --force` / `branch -D`）只属编排者 |
| I6 | 任务卡 JSON 是**基线的一部分**，派发前必须已存在于 `$BASE`；worktree 内不得增删卡片 |
| I7 | 波次开始前主线必须收敛（路径 A 或 B，见 §5）；脏且未冻结的主线上**禁止开第二个槽位** |
| I8 | `.worktrees/` 与 `.cargo-target/` 必须先于第一个 worktree 进入 `.gitignore` |

## 3. 命名与目录

```
<repo-root>                 ← 主线工作区（波次期间冻结）
├── .worktrees/                       ← 槽位目录，gitignore
│   ├── wt-1/                         ← 槽位 1 的完整检出
│   ├── wt-2/
│   └── wt-3/
└── .cargo-target/                    ← 构建产物，gitignore
    ├── wt-1/                         ← 槽位 1 专属 target（与槽位同生命周期）
    ├── wt-2/
    └── wt-3/
```

| 项 | 规则 | 例 |
|---|---|---|
| 槽位 | `wt-<N>`，N ∈ 1..3，**长期存在、跨任务复用** | `wt-2` |
| 分支 | `agent/<任务号>`，一任务一分支，**不复用、不重命名** | `agent/J45`、`agent/W28-T3` |
| 基线 | 一个波次一个 `$BASE`，波内所有任务分支同基 | `$BASE = 30565ea…` |
| 台账 | 波次开始前记 `$BASE` / `$PRE`，每任务记 分支名 / 槽位 / 结论 | 写进当波 fix-plan 文档 |

槽位为什么放仓库内而不是 `../`：① 沙箱与工作目录约定；② `git worktree add` 对嵌套路径无限制（F1 实测在 `tmp/` 下建成）；
③ 与主线同盘，硬链接/缓存行为一致。代价是必须 gitignore（I8）。

槽位上限 3 的依据：8 核 / 14G 内存（F8）。并发 4 个 `cargo test --workspace` 会内存 thrash，
且每个槽位一份 target 会让磁盘与 IO 同时吃紧。**上限是裁定，不是建议**；要提上限先加机器。

## 4. 生命周期

### S0 前置检查（编排者，波次开始前一次）

```bash
REPO=<repo-root>
grep -qE '^\.worktrees/$' "$REPO/.gitignore" || echo "缺 .worktrees/，先补"
grep -qE '^\.cargo-target/$' "$REPO/.gitignore" || echo "缺 .cargo-target/，先补"
git -C "$REPO" worktree list --porcelain      # 看现有槽位与分支占用
```

`.gitignore` 追加两行（**必须早于第一个 worktree**，见 §5 的快照吸入风险）：

```
.worktrees/
.cargo-target/
```

### S1 认领槽位

```bash
git -C "$REPO" worktree list --porcelain
```

输出以空行分隔，每段含 `worktree <path>` 与 `branch refs/heads/<name>`；第一条恒为主线。
取 1..3 中**第一个不出现在输出里**的 N 作为本任务槽位。三个全占 → 排队等待，
**不得抢占、不得复用他人槽位、不得 `rm -rf` 别人的目录**。

### S2 取基线并建 worktree

```bash
BASE=$(git -C "$REPO" rev-parse HEAD)          # 或 §5 路径 B 的快照 SHA
git -C "$REPO" worktree add -b agent/J45 "$REPO/.worktrees/wt-1" "$BASE"
mkdir -p "$REPO/.cargo-target/wt-1"
```

`-b <branch>` 同时完成「建分支 + 检出」；路径已存在时 git 直接 fatal（F1），不会覆盖。

### S3 在 worktree 内做卡

```bash
cd "$REPO/.worktrees/wt-1"
export CARGO_TARGET_DIR="$REPO/.cargo-target/wt-1"    # 任何 cargo 命令之前必须 export
APIARIST_CARD_MAX_TOKENS=6000 python3 scripts/run_card.py --card J45
```

**`run_card.py` 零改动即可用**：它的 `ROOT` 由 `__file__` 解析（run_card.py:28），在 worktree 内
跑就指向 worktree 根；于是 `read_window()` 读的是基线源码、`backup()/restore()` 快照的是 worktree
文件、`cargo check -p`/`cargo test -p` 编的是 worktree 代码、结尾的 `git diff --stat`（:357）
看的是 worktree 分支。这是本规范**不新增脚本**的原因。

### S4 worktree 内跑门禁五条

```bash
cd "$REPO/.worktrees/wt-1"
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
bash scripts/check_rs_lines.sh
python3 scripts/unwrap_scan.py --gate
```

三条自研脚本按 F5 自动作用域到 worktree，无需传参。
**不要指望 pre-commit 替你跑门禁**：钩子只在 `git commit` 时触发，S4 是提交前的显式验证。
2026-12-09 口径（AGENTS.md §1）：单卡迭代期只跑定向检查（模块级 `cargo test -p <crate>
--lib <路径>`、fmt/clippy 限受影响 crate），S4 五条全量在提交收口时跑一次即可；
`cargo test --workspace` 全量回归在每个编排批次最后一个任务结束后统一再跑一次，
迭代中途不要每改一点就跑全量。

### S5 提交任务分支

```bash
git -C "$REPO/.worktrees/wt-1" add -A
git -C "$REPO/.worktrees/wt-1" commit -m "feat(scope): J45 <一句话>"
```

按 F2/F6，钩子在 worktree 内生效且跑在 worktree 根。**不得 `--no-verify`**（AGENTS.md §1）。

### S6 编排者合并（仅主线、仅编排者）

```bash
PRE=$(git -C "$REPO" rev-parse HEAD)     # 记进台账，整波回滚用
git -C "$REPO" merge --no-ff agent/J45 -m "merge: J45 (W28)"
```

`--no-ff` 保留每任务的合并点，使「整波回滚」有明确靶点。合并后主线立刻重跑 S4 五条。

冲突处置：

```bash
git -C "$REPO" merge --abort      # 放弃本次合并，任务分支原封不动
```

然后人工裁定，并把这两个任务**回写进冲突组表**（§0 弱点 1 的修复闭环）。
禁止 `-X ours` / `-X theirs` 一把梭——那等于把静默互踩换成静默丢改动。

### S7 槽位回收与复用

任务合并（或明确弃用）后，槽位留给下一个任务，**保住 target 缓存**：

```bash
WT="$REPO/.worktrees/wt-1"
test -z "$(git -C "$WT" status --porcelain)" || echo "槽位脏，先收尾再复用"
BASE_NEW=$(git -C "$REPO" rev-parse HEAD)
git -C "$WT" switch --detach "$BASE_NEW"
git -C "$WT" switch -c agent/J46
git -C "$WT" clean -xfd                 # 因 I3 外置了 target，这里删不到构建产物
```

波次结束时彻底回收（编排者）：

```bash
git -C "$REPO" worktree remove "$REPO/.worktrees/wt-1"
git -C "$REPO" branch -d agent/J45      # 只在已合并时删得掉；未合并 git 会拒绝
git -C "$REPO" worktree prune
```

`branch -d` 拒绝即说明该任务未合并 → 保留分支，**不得升级成 `-D`**。

## 5. 基线获取与「脏工作区」硬裁定

### 路径 A（推荐）：波次前把主线收敛成一次提交

```bash
git -C "$REPO" status --short           # 期望为空
git -C "$REPO" add -A && git -C "$REPO" commit -m "wip: W28 并发波次基线"
BASE=$(git -C "$REPO" rev-parse HEAD)
```

主线干净、`$BASE` 明确、合并与回滚都有干净靶点。与 AGENTS.md §4「保持 `git status` 干净」一致。

### 路径 B（主线不允许提交时的降级）：临时 index 生成脏快照

```bash
IDX=$(mktemp -u "${TMPDIR:-/tmp}/apiarist-base-index.XXXXXX")
GIT_INDEX_FILE="$IDX" git -C "$REPO" read-tree HEAD
GIT_INDEX_FILE="$IDX" git -C "$REPO" add -A
TREE=$(GIT_INDEX_FILE="$IDX" git -C "$REPO" write-tree)
BASE=$(git -C "$REPO" commit-tree "$TREE" -p HEAD -m "snapshot: W28 并发波次基线")
rm -f "$IDX"; echo "$BASE"
```

性质（F4 实测）：只读工作区、只写临时 index，主线的 `git status` 与 index **分毫不动**；
`git add -A` 遵守 `.gitignore`，所以 `target/`、`logs/`、`tmp/` 不进快照。

代价（必须知情）：

1. 主线仍脏 → 任务改动合并回来会与主线未提交改动混在同一份工作区，归因困难；
2. 因此路径 B 下**主线冻结是硬要求**（I2），且每合并一个任务立刻人工核对 `git status`；
3. 快照是游离 commit，所有任务分支删除后会被 `git gc` 回收 → 台账必须记下 `$BASE`；
4. `git add -A` 会把当时所有未跟踪的非忽略文件吸进快照。**这就是 I8 顺序硬约束的由来**：
   `.worktrees/` 没先进 `.gitignore` 就建了槽位，快照会把整个嵌套 worktree 当普通文件收进去，
   之后每个从该快照拉出的 worktree 都带着一份死副本。

### 硬裁定：脏工作区与并发隔离互斥

二选一，不得骑墙：

| 选择 | 前提 | 代价 |
|---|---|---|
| 开并发槽位 | 主线先收敛（路径 A 或 B）+ 波次期间冻结 | 每波多一次基线提交 |
| 保持主线常年脏 | 退回单卡串行 + `run_card.py` 的 `target/cards/backup/` 快照回滚 | 失去并发，冲突只能靠人工排波避免 |

**在主线脏且未冻结的情况下开第二个槽位，是本规范明确禁止的状态。**

## 6. 构建产物：为什么必须每槽位独立 target

默认行为（不设 `CARGO_TARGET_DIR`）就是每 worktree 一份 `target/`，本规范进一步把它**外置**到
`<repo>/.cargo-target/wt-<N>`，理由是两条：

1. **共享 target 会出无法归因的假红/假绿。** cargo 的 build-dir 锁只在*构建期*持有，
   `cargo test` 在**运行测试之前就释放了锁**。两个槽位若共享 target，同名测试二进制路径相同
   （metadata hash 由 crate 名 + features + profile 决定，不含源码内容差异），
   后构建的会覆盖先构建的 → 先跑的那个可能执行到别人的二进制。
2. **外置之后 `git clean -xfd` 才安全。** S7 的槽位复用要删未跟踪残留；若 target 在 worktree 内，
   这条命令会连 9.8G 缓存一起删掉，槽位复用当场失去意义。

磁盘账（F8）：3 槽位 × 约 6–10G ≈ 20–30G，可用 325G，可承受。
冷构建账：每槽位首次 `cargo check/test` 要重编依赖树（gpui 等）。
**槽位是长期目录、target 随槽位存活**，这笔钱是「每槽位一次」而不是「每任务一次」——
这正是 S7 选择复用槽位而不是每任务重建的原因。

## 7. 红线：全仓级操作

对象库（`.git/objects`）、config、stash ref、worktree 注册表都是**所有 worktree 共享**的。
以下操作只能编排者做，worker / 模型任务一律禁止：

| 禁止 | 为什么 |
|---|---|
| `git stash` / `git stash pop` / `git stash create`（worker 侧） | stash ref 仓库级共享，两个槽位同时 stash 会互相吞改动 |
| `git gc` / `git repack` / `git prune` | 影响所有 worktree 的对象库；正在被检出的对象有被回收的风险 |
| `git worktree prune` / `git worktree remove --force <他人槽位>` | 会抹掉别人未合并的工作区 |
| `git branch -D <非本任务分支>` | 直接丢提交 |
| `git push` | 本仓无远端（F7）；一旦加了远端，此条升级为「任何情况下禁止 worker 推」 |
| 直接改 `.git/` 下任何文件 | 绕过 git 的一致性检查 |
| 在主线工作区 `<repo-root>` 直接改代码 | 违反 I2，波次期间主线冻结 |

## 8. 失败处理矩阵

| 症状 | 根因 | 处置 |
|---|---|---|
| `fatal: '<branch>' is already used by worktree at '...'` | 同分支被两个 worktree 检出（F1 硬限制） | 换任务号或换槽位；**不得** `--force` |
| `fatal: '<path>' already exists` | 槽位已被占 | 取下一个空槽号；**不得** `rm -rf` 他人槽位 |
| 主线 `git status` 冒出 `.worktrees/` 一大片未跟踪 | I8 顺序错了 | 立刻补 `.gitignore`；若已生成含 `.worktrees/` 的快照，**重建基线**，不要在坏快照上继续 |
| 两个槽位同时 `cargo test` 出现归因不明的失败 | 违反 I3，测试二进制互相覆盖 | 检查每条 cargo 命令的 `CARGO_TARGET_DIR`；重跑受影响任务 |
| worktree 里提交没跑门禁 | 误以为钩子会自动拦 | 钩子只在 commit 时触发且需 `core.hooksPath` 生效（F2）；S4 必须显式跑 |
| 合并冲突 | 两任务碰了同一文件，冲突组表漏登 | `merge --abort` → 人工裁定 → **回写冲突组表** |
| 槽位 `status` 脏且分支未合并 | 上一任务没收尾 | 编排者裁定合并或弃用；worker 不得替他决定 |
| `run_card.py` 报「锚点失效」 | 卡片 `read`/`anchors` 与 `$BASE` 源码不符 | 卡片属于基线（I6）：重算窗口 → 提交进新基线 → 重派，不要在 worktree 里手改卡片 |

## 9. 与现有派发机制的接线

| 事项 | 裁定 |
|---|---|
| `scripts/run_card.py` | **零改动**。`ROOT` 由 `__file__` 解析，在 worktree 内跑即自动作用域正确（§4 S3） |
| 任务卡 JSON | 属于基线。派发前必须已提交进 `$BASE`（I6）；worktree 内不得增删卡片 |
| `files_allow` 白名单 | **保留，不可被 worktree 替代**。worktree 解决「任务之间」的冲突，白名单解决「任务越界改无关文件」，两道闸各管一件事 |
| `target/cards/backup/` 快照回滚 | **保留**。它管的是「单卡失败恢复到跑卡前」；worktree 管的是「任务之间隔离」。回滚到 HEAD 仍然禁止（本仓常年脏的老问题没消失） |
| 冲突组表 G1–G11 | **保留但降级为优化项**。有了 worktree，同波同组不再是灾难而是合并冲突；但排波仍能减少人工裁定量，且每次合并冲突都要回写这张表 |
| `crates/apiarist-core` 的 orchestrator | 无调用关系，不要混用术语（见文首「不适用范围」） |

## 10. 验收清单

- [ ] `.gitignore` 含 `.worktrees/` 与 `.cargo-target/`，且早于第一个 worktree 存在（I8）
- [ ] 台账记了本波的 `$BASE`、`$PRE`、每任务的 分支名 / 槽位 / 结论
- [ ] `git worktree list --porcelain` 里每个 `wt-N` 挂唯一分支，无重名（I1）
- [ ] 每条 cargo 命令都带 `CARGO_TARGET_DIR=<repo>/.cargo-target/wt-N`（I3）
- [ ] 每条任务分支都在**自己的 worktree 内**跑完 S4 五条门禁且全绿
- [ ] 每个任务分支都经编排者 `merge --no-ff` 回主线，合并后主线重跑 S4
- [ ] 全程零 `git stash`、零 `--no-verify`、零在主线工作区直接改代码（I2 / I5 / §7）
- [ ] 波次结束回收槽位：`worktree remove` + 已合并分支 `branch -d` + `worktree prune`
- [ ] 每次合并冲突都回写进了冲突组表（§0 弱点 1 的闭环）

## 11. 已知限制与不做的事

- **worktree 不是安全沙箱。** 它隔离的是文件写入作用域，不隔离进程权限、网络、用户全局状态
  （`~/.cargo`、系统服务、端口占用）。本仓 `docs/security.md` 已有「worktree 不是安全沙箱」的裁定，此处沿用。
- **对象库共享**：磁盘上对象只存一份，`gc` 会同时影响所有 worktree，故 §7 把 gc 列为编排者专属。
- **同分支互斥不可绕过**（F1），一任务一分支是设计前提。
- **冷构建成本不消失**，只被槽位复用摊薄（§6）。
- **不做**：不给 `run_card.py` 加 `--worktree` 参数（没必要，`__file__` 已经解决）；
  不引入 worktree 管理脚本（命令量小且全部可逐条复核，加脚本反而多一个要维护的真相源）；
  不做自动合并（合并是裁定行为，必须有人在场）。