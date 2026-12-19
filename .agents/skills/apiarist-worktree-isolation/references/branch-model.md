# 分支模型（开发工作流层）

> 本文件是 `.agents/skills/apiarist-worktree-isolation/SKILL.md` 的展开参考。
> 裁定依据：`docs/design/git-worktree-isolation-spec.md`（v2）。
> 管的是 apiarist 仓外开发工作流（人 / 本地模型任务卡）；产品运行时层的 worktree
> （`<data_dir>/worktrees/<projectId>/`，`worktree/*` RPC）不适用本文件。

## 1. 命名与归属

| 项 | 规则 | 例 |
|---|---|---|
| 任务分支 | `agent/<任务号>`，一任务一分支，**不复用、不重命名** | `agent/J45`、`agent/V2-01` |
| 槽位 | `wt-<N>`（N ∈ 1..N，默认上限 3），长期存在、跨任务复用 | `wt-2` |
| 工作目录 | `<repo>/.worktrees/wt-<N>`（已 gitignore） | `.worktrees/wt-1` |
| 构建产物 | `<repo>/.cargo-target/wt-<N>`（已 gitignore，每槽位独立） | `.cargo-target/wt-1` |
| 历史遗留 | `refactor/*` 仅存量保留，**不再新建**；清理见 §6 | `refactor/K01` |

- 同一分支同一时刻只能被一个 worktree 检出（git 硬限制，`fatal: '<branch>' is already
  used by worktree at '...'`）。遇到就换任务号或换槽位，不得 `--force`。
- 任务号取任务卡 `id` 或批次号（保持与台账一致）。

## 2. 基线与远端

「主线」= 主线工作区 `<repo>` 当前检出的分支及其 HEAD。它可能是 `main`，也可能是当前工作分支
（如 `refactor/V2-01-readonly-intake`）——以 `git -C <repo> symbolic-ref --short HEAD` 为准，
**不要擅自把主线切回 `main`**。

开波前（编排者）：

```bash
git -C "$REPO" fetch origin
git -C "$REPO" symbolic-ref --short HEAD              # 记下主线分支名
git -C "$REPO" rev-parse HEAD                         # 记下 $BASE
git -C "$REPO" status --short                         # 干净 → 路径 A；脏且冻结 → 路径 B
```

远端关系三态：

| 状态 | 判定 | 动作 |
|---|---|---|
| 落后 `origin/main` | `git rev-list --left-right --count HEAD...origin/main` 右侧 > 0 且左侧 = 0 | 先 `git merge --ff-only origin/main` 对齐再开波 |
| 领先 `origin/main` | 左侧 > 0 | 未推送的本地提交，合法；台账记明，不阻塞 |
| 分叉 | 两侧都 > 0 | **停**，由人处理后再开波 |

基线取 `$BASE = git rev-parse HEAD`（路径 A：主线干净）或临时 index 脏快照（路径 B，主线冻结、
台账记死 `$BASE`）。波内所有任务分支同基。

## 3. 生命周期

```
建分支 worktree add -b agent/<任务号>
→ 做卡（只在槽位内写）→ 定向检查 → 提交（S5）
→ 合并前同步（§4）→ 编排者 merge --no-ff（S6）
→ branch -d 删分支 → 槽位复用或 worktree remove（S7）
```

任务分支从建出到删除之前，不切别的任务、不改名、不被第二个 worktree 检出。

## 4. 同步主线（任务期间主线前进过）

在任务 worktree 内把最新主线**合进**任务分支：

```bash
git -C "$REPO/.worktrees/wt-1" merge main      # 或用台账记下的主线分支名
# 有冲突按 §5 处理；无冲突则重跑该卡 S4 定向检查，必要时提交 merge commit
```

- **不用 rebase**：改写历史会破坏可追溯性，还会逼出 force-push；本仓禁止 agent force-push。
- 同步后必须重跑该卡检查再交编排者合并，否则合并的是未验证过的组合。

## 5. 集成顺序与冲突裁定

集成由**编排者**在主线工作区执行，一次只合一个，按任务依赖顺序：

```bash
PRE=$(git -C "$REPO" rev-parse HEAD)                  # 记台账，整波回滚靶点
git -C "$REPO" merge --no-ff agent/J45 -m "merge: J45 (W28)"
# 立刻重跑 S4 五条；整波最后一个任务合并后跑一次 cargo test --workspace
```

冲突处置（禁止 `-X ours` / `-X theirs`）：

1. 主线 `git merge --abort`（任务分支原封不动）。
2. 编排者裁定归属：哪个任务的改动该保留、契约怎么定。
3. 在**任务 worktree** 内把最新主线合进 `agent/<任务号>`，人工解冲突，重跑 S4 定向检查并提交。
4. 回到主线重新 `merge --no-ff`；合并后重跑主线门禁。
5. 把这两个任务回写进冲突组表（`docs/design/session-tab-fix-plan-for-local-model.md` §3）。

注意：无冲突合并 ≠ 语义正确。两个各自通过检查的分支合在一起仍可能语义冲突（重命名、接口
契约、生成文件），所以「合并后主线重跑门禁 + 波次末全量回归」不可省。

## 6. 清理

| 对象 | 动作 | 约束 |
|---|---|---|
| 已合并任务分支 | `git -C "$REPO" branch -d agent/J45` | `-d` 拒绝即未合并 → 保留，**不得 `-D`** |
| 未合并 / 明确弃用的分支 | 保留 | 由人裁定去留 |
| 任务 worktree | `git -C "$REPO" worktree remove <path>`（脏则先收尾） | 不得 `--force` 他人槽位 |
| 历史遗留分支（`refactor/*` 等） | 人确认后清 | `git branch --merged` 列候选，逐条人工核对再 `branch -d`，不批量 `-D` |
| 失联 worktree 注册项 | `git -C "$REPO" worktree prune` | 仅编排者 / 人 |

## 7. 推送与 PR 边界

- **worker / agent 一律不得 `git push`、`--force`、创建远端引用**；红线见 SKILL.md。
- **人**负责 push：`git push origin agent/<任务号>` 或推主线；是否开 PR、合到哪条分支由人决定。
- **agent 可协助准备 PR 材料**（不执行 push）：
  - `git -C "$REPO" diff --stat main...agent/<任务号>` 变更清单；
  - PR 标题与描述（改了什么 / 为什么 / 风险 / 回滚）；
  - 自测与门禁输出摘要（S4 五条尾行、全量回归结果）；
  - 未决问题清单。
- 任务分支默认只在本地；是否推到远端由人决定。

## 8. 并发上限

- worktree 槽位数：默认 3；按机器实测提上限，见 SKILL.md S0 探测公式。
- 模型侧：本地模型 fleet 同模型最多 8 并发（radiance），apiarist 单 scope 最多 5 卡
  （`docs/decisions/0035-local-model-fleet-wave-concurrency.md`）。
- **有效并发 = min(模型并发上限, 槽位数, 本波卡数)**；三者任一为 1 就不要指望并行。