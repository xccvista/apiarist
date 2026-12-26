# 分支收敛报告（2026-12-26）

## 结论

- 仓库本地 `83` 个分支全部收敛到 `dev`：库存表 `76` 个分支与本次本地模型核对产生的 `7` 个 worker 分支（`apiarist/wt-47..53`）均为 `dev` 祖先，`git branch --no-merged dev` 输出为空。
- `dev` 从 `main`（`5d334cf`）起步。真实并入内容两处：
  - `agent/V2-03-page-tabs`（`3501e0c`）：页面栏/文件页只读渲染批 1–4，35 文件 +1703。
  - `agent/nano-simplify`（`8f4464b`）：重构 + 报告，仅 `crates/apiarist-core/src/tools/search/grep.rs` 冲突；保留 `main` 的单文件根/分页零匹配修复与 `nano-simplify` 的 `super::rel_posix` 抽离，定向测试 30 passed。
- 其余 `39` 个经核实无新增内容的分支由 `07e882d` 用 `-s ours` 一次记录祖先关系（不改 `dev` 工作树）：V2-03 中间批次被取代 10 个、补丁等价 15 个、旧修复/旧测试被取代 4 个、测试探针 10 个。
- `main` 未改写；所有原分支 refs 保留，未删除分支。

## 本地模型编排与主 agent 复核

- 编排方式：`apiarist` 隔离内核（`20261226-010000`）项目 `converge-dev`，项目根为 `dev` 工作区，worker worktree 隔离；角色 `implement`，显式模型 `qwen4-35b-a3b-iq8r`；共 3 个 scope、7 张卡，全部 `verified`。
- 第一波 `converge-audit-wave1`（5 卡）：
  - `audit-01` 库存表完整性：模型首轮脚本切列口径出错，误报 `MISSING=13` / FAIL；主 agent 用 Python `csv` 独立复核确认库存表 76 行、5 列、76 个分支全部存在，随后派 `audit-01b` 用 `Import-Csv -Delimiter ([char]9)` 复跑：`ROWS=76`、`EMPTY=`、`MISSING=`，PASS 并更正 `audit-01`。
  - `audit-02`：30 个「已并入 main」分支全部出现在 `git branch --merged main`，PASS。
  - `audit-03`：15 个 `apiarist/wt-32..46` 的 `git cherry main <branch>` 非空且全为 `-`，PASS。
  - `audit-04`：`wt-6/8/11` 为 `agent/V2-03-page-tabs` 祖先、10 个被取代分支不是其祖先、`agent/V2-03-page-tabs` 已并入 `dev`，PASS。
  - `audit-05`：其余 15 个分支 tip 与库存表逐一一致，PASS。
- 第二波 `converge-audit-wave2`（1 卡）：`audit-01b` 修正复核，PASS。
- 第三波 `converge-audit-final`（1 卡）：`audit-06` 核对库存 76 分支全部为 `dev` 祖先、除自身分支外无未并入分支，PASS；主 agent 合并其分支后独立复跑 `git branch --no-merged dev` 为空、76/76 为 `dev` 祖先。

## 门禁与提交

| 提交 | 内容 | 验证 |
|---|---|---|
| `3501e0c` | merge `agent/V2-03-page-tabs` | pre-commit 全量门禁通过（cargo test --workspace、fmt、clippy、行数、零 panic 扫描、性能门禁 5/5） |
| `32dc205` | 提交库存表 `inventory.tsv`（76 行） | 纯文档跳过 Rust 门禁 |
| `8f4464b` | merge `agent/nano-simplify`（解决 `grep.rs` 冲突） | 定向 `tools::search` 30 passed；pre-commit 全量门禁通过（含性能门禁 5/5） |
| `18c8501` | 合入第一波 5 张核对卡产物（`wt-47..51` 八爪合并） | 纯文档跳过 Rust 门禁 |
| `ef79030` | 合入 `audit-01b`（`wt-52`） | 纯文档跳过 Rust 门禁 |
| `07e882d` | `-s ours` 收敛 39 个分支 | 工作树不变；纯记录提交 |
| `18d9f45` | 合入 `audit-06`（`wt-53`） | 纯文档跳过 Rust 门禁 |

## 76 个库存分支逐项处置

| # | 分组 | 分支 | tip | 处置 | 依据 |
|---|---|---|---|---|---|
| 1 | 基线 | `main` | `5d334cf17` | 主线基线；dev 由 main 5d334cf 起步 |  |
| 2 | 目标 | `dev` | `5d334cf17` | 收敛目标分支（从 main 新建） |  |
| 3 | 真实合入 | `agent/V2-03-page-tabs` | `d5164a5fa` | 直接合并进 dev（含批1-4 页面栏/文件页只读渲染） | V2-03 批1-4；35 文件 +1703 |
| 4 | 真实合入 | `agent/nano-simplify` | `51c0eb756` | 直接合并进 dev（解决 grep.rs 冲突） | 重构+报告 44 文件 |
| 5 | 已并入 main | `agent/tool-fix` | `5d334cf17` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 6 | 已并入 main | `agent/verify-fix-guard` | `630d9126b` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 7 | 已并入 main | `agent/verify-gate` | `835b58a32` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 8 | 已并入 main | `apiarist/wt-22` | `a6277ed4f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 9 | 已并入 main | `apiarist/wt-23` | `41d650be7` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 10 | 已并入 main | `apiarist/wt-24` | `04817a816` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 11 | 已并入 main | `apiarist/wt-25` | `41cda1f58` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 12 | 已并入 main | `codex/docs-baseline` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 13 | 已并入 main | `refactor/K00` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 14 | 已并入 main | `refactor/K01` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 15 | 已并入 main | `refactor/K02` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 16 | 已并入 main | `refactor/K03` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 17 | 已并入 main | `refactor/K04` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 18 | 已并入 main | `refactor/K05` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 19 | 已并入 main | `refactor/K06` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 20 | 已并入 main | `refactor/K07` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 21 | 已并入 main | `refactor/K08` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 22 | 已并入 main | `refactor/K09` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 23 | 已并入 main | `refactor/O21-intake` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 24 | 已并入 main | `refactor/O21-native` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 25 | 已并入 main | `refactor/V2-01-02-baseline` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 26 | 已并入 main | `refactor/V2-01-readonly-intake` | `2dde013fb` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 27 | 已并入 main | `refactor/V2-01-registration` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 28 | 已并入 main | `refactor/V2-09-inbox` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 29 | 已并入 main | `refactor/V2-09-live` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 30 | 已并入 main | `refactor/V2-09-native` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 31 | 已并入 main | `refactor/V2-09-reshape` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 32 | 已并入 main | `refactor/kn-tree-docs` | `8a955e56f` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 33 | 已并入 main | `refactor/ui-design-v2` | `097372582` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 34 | 已并入 main | `refactor/windows-native` | `cee496356` | 已包含（main 祖先，dev 由 main 起步） | git merge-base --is-ancestor 成立 |
| 35 | V2-03 簇 | `apiarist/wt-1` | `4f3079e4f` | 被 agent/V2-03-page-tabs 最终版取代；-s ours 记录收敛 | 中间批次文件为旧版；不进 dev 工作树 |
| 36 | V2-03 簇 | `apiarist/wt-10` | `5655407db` | 被 agent/V2-03-page-tabs 最终版取代；-s ours 记录收敛 | 中间批次文件为旧版；不进 dev 工作树 |
| 37 | V2-03 簇 | `apiarist/wt-11` | `18a71c58f` | 随 agent/V2-03-page-tabs 合入（其祖先） | git merge-base --is-ancestor <b> agent/V2-03-page-tabs 成立 |
| 38 | V2-03 簇 | `apiarist/wt-12` | `70e14715b` | 被 agent/V2-03-page-tabs 最终版取代；-s ours 记录收敛 | 中间批次文件为旧版；不进 dev 工作树 |
| 39 | V2-03 簇 | `apiarist/wt-13` | `3c8b0c1ef` | 被 agent/V2-03-page-tabs 最终版取代；-s ours 记录收敛 | 中间批次文件为旧版；不进 dev 工作树 |
| 40 | V2-03 簇 | `apiarist/wt-2` | `bbace8884` | 被 agent/V2-03-page-tabs 最终版取代；-s ours 记录收敛 | 中间批次文件为旧版；不进 dev 工作树 |
| 41 | V2-03 簇 | `apiarist/wt-3` | `65dd61b23` | 被 agent/V2-03-page-tabs 最终版取代；-s ours 记录收敛 | 中间批次文件为旧版；不进 dev 工作树 |
| 42 | V2-03 簇 | `apiarist/wt-4` | `a90a601b1` | 被 agent/V2-03-page-tabs 最终版取代；-s ours 记录收敛 | 中间批次文件为旧版；不进 dev 工作树 |
| 43 | V2-03 簇 | `apiarist/wt-5` | `6b960fdd6` | 被 agent/V2-03-page-tabs 最终版取代；-s ours 记录收敛 | 中间批次文件为旧版；不进 dev 工作树 |
| 44 | V2-03 簇 | `apiarist/wt-6` | `28d6f5b04` | 随 agent/V2-03-page-tabs 合入（其祖先） | git merge-base --is-ancestor <b> agent/V2-03-page-tabs 成立 |
| 45 | V2-03 簇 | `apiarist/wt-7` | `51956a0db` | 被 agent/V2-03-page-tabs 最终版取代；-s ours 记录收敛 | 中间批次文件为旧版；不进 dev 工作树 |
| 46 | V2-03 簇 | `apiarist/wt-8` | `28d6f5b04` | 随 agent/V2-03-page-tabs 合入（其祖先） | git merge-base --is-ancestor <b> agent/V2-03-page-tabs 成立 |
| 47 | V2-03 簇 | `apiarist/wt-9` | `dec9b7eb9` | 被 agent/V2-03-page-tabs 最终版取代；-s ours 记录收敛 | 中间批次文件为旧版；不进 dev 工作树 |
| 48 | 补丁等价 | `apiarist/wt-32` | `4e26c9a5a` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 49 | 补丁等价 | `apiarist/wt-33` | `8b98e3f7f` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 50 | 补丁等价 | `apiarist/wt-34` | `5ac144381` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 51 | 补丁等价 | `apiarist/wt-35` | `6688c0e57` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 52 | 补丁等价 | `apiarist/wt-36` | `ae2bcb908` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 53 | 补丁等价 | `apiarist/wt-37` | `41e531002` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 54 | 补丁等价 | `apiarist/wt-38` | `a064dfbf1` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 55 | 补丁等价 | `apiarist/wt-39` | `84a136a65` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 56 | 补丁等价 | `apiarist/wt-40` | `502a9d07e` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 57 | 补丁等价 | `apiarist/wt-41` | `bc383c3fe` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 58 | 补丁等价 | `apiarist/wt-42` | `ef902f1d9` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 59 | 补丁等价 | `apiarist/wt-43` | `0619a50e9` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 60 | 补丁等价 | `apiarist/wt-44` | `209f74048` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 61 | 补丁等价 | `apiarist/wt-45` | `9fe5af218` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 62 | 补丁等价 | `apiarist/wt-46` | `360bd5a4b` | git cherry main 全为 -（已 cherry-pick 入 main）；-s ours 记录收敛 | 补丁等价，不改 dev 树 |
| 63 | 旧修复被取代 | `apiarist/wt-19` | `6d54bd145` | main 1ff6db5 已含等价修复（dispatch.rs 逐字节一致）；-s ours 记录收敛 | 交付报告 delivery-report.md 留分支 |
| 64 | 旧修复被取代 | `apiarist/wt-20` | `1113398e0` | main a6277ed 后续版本取代（task_verify.rs 主分支更新）；-s ours 记录收敛 | 交付报告 delivery-report.md 留分支 |
| 65 | 旧测试被取代 | `apiarist/wt-21` | `5f7256ba2` | main 同名测试文件已为超集（分支独有测试函数 0）；-s ours 记录收敛 | task_verify_epoch.rs |
| 66 | 旧测试被取代 | `apiarist/wt-26` | `a0f939c2c` | main 同名测试文件已为超集（分支独有测试函数 0）；-s ours 记录收敛 | receipt.rs |
| 67 | 测试探针 | `apiarist/wt-14` | `25653e6bf` | 测试探针产物（sandbox_probe/*）；-s ours 记录收敛 | 仅测试产物且含本机路径，不进 dev 工作树 |
| 68 | 测试探针 | `apiarist/wt-15` | `bb772c1b0` | 测试探针产物（sandbox_probe/*）；-s ours 记录收敛 | 仅测试产物且含本机路径，不进 dev 工作树 |
| 69 | 测试探针 | `apiarist/wt-16` | `eb179cbdc` | 测试探针产物（sandbox_probe/*）；-s ours 记录收敛 | 仅测试产物且含本机路径，不进 dev 工作树 |
| 70 | 测试探针 | `apiarist/wt-17` | `d01e6115b` | 测试探针产物（sandbox_probe/*）；-s ours 记录收敛 | 仅测试产物且含本机路径，不进 dev 工作树 |
| 71 | 测试探针 | `apiarist/wt-18` | `8e3233f5c` | 测试探针产物（sandbox_probe/*）；-s ours 记录收敛 | 仅测试产物且含本机路径，不进 dev 工作树 |
| 72 | 测试探针 | `apiarist/wt-27` | `da036bbae` | 复核说明测试文档（docs/review-probe/*）；-s ours 记录收敛 | 测试用途虚拟文档，不进 dev 工作树 |
| 73 | 测试探针 | `apiarist/wt-28` | `53ae15a1f` | 复核说明测试文档（docs/review-probe/*）；-s ours 记录收敛 | 测试用途虚拟文档，不进 dev 工作树 |
| 74 | 测试探针 | `apiarist/wt-29` | `066d43d18` | 复核说明测试文档（docs/review-probe/*）；-s ours 记录收敛 | 测试用途虚拟文档，不进 dev 工作树 |
| 75 | 测试探针 | `apiarist/wt-30` | `d2fd60ef2` | 复核说明测试文档（docs/review-probe/*）；-s ours 记录收敛 | 测试用途虚拟文档，不进 dev 工作树 |
| 76 | 测试探针 | `apiarist/wt-31` | `b3a28d8c9` | 复核说明测试文档（docs/review-probe/*）；-s ours 记录收敛 | 测试用途虚拟文档，不进 dev 工作树 |

## 本地模型核对 worker 分支（7 个）

| 分支 | tip | 产物 | 结论 |
|---|---|---|---|
| `apiarist/wt-47` | `45100a379` | `docs/research/branch-convergence/audit-01-inventory.md` | 首轮误报 FAIL（脚本切列口径），保留为历史记录，由 audit-01b 更正 |
| `apiarist/wt-48` | `c4f8cd287` | `docs/research/branch-convergence/audit-02-merged-main.md` | PASS |
| `apiarist/wt-49` | `9185503e8` | `docs/research/branch-convergence/audit-03-patch-equivalent.md` | PASS |
| `apiarist/wt-50` | `b9ab2bb47` | `docs/research/branch-convergence/audit-04-v2-03-cluster.md` | PASS |
| `apiarist/wt-51` | `d3a693da4` | `docs/research/branch-convergence/audit-05-others-tips.md` | PASS |
| `apiarist/wt-52` | `eab99d776` | `docs/research/branch-convergence/audit-01b-inventory-recheck.md` | PASS |
| `apiarist/wt-53` | `7a46550e4` | `docs/research/branch-convergence/audit-06-final-convergence.md` | PASS |

## 未并入 dev 工作树的独有文档（原分支保留可查）

| 分支 | 文件 | 原因 |
|---|---|---|
| `apiarist/wt-1` | `delivery-view-state-v2-types.md` | V2-03 旧批次交付说明，被最终版代码取代 |
| `apiarist/wt-3` | `delivery-view-state-store-v2.md` | 同上 |
| `apiarist/wt-4` | `delivery-view-state-mod-pages.md` | 同上 |
| `apiarist/wt-19` | `delivery-report.md` | dispatch 收尾竞态修复交付报告，`main` 已含代码提交 |
| `apiarist/wt-20` | `delivery-report.md` | task_verify 迟到失败守卫交付报告，`main` 已含代码提交 |

## 核对文件索引

- `inventory.tsv`：76 个分支库存表（group / branch / tip / disposition / evidence）。
- `audit-01-inventory.md`、`audit-01b-inventory-recheck.md`、`audit-02-merged-main.md`、`audit-03-patch-equivalent.md`、`audit-04-v2-03-cluster.md`、`audit-05-others-tips.md`、`audit-06-final-convergence.md`：本地模型 3 波核对产物。
- 终局复现：`git branch --no-merged dev`（应为空）；对 `inventory.tsv` 每行执行 `git merge-base --is-ancestor <branch> dev`（应全部为 0）。
