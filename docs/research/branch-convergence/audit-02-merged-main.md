# Audit-02：核对 30 个「已并入 main」分支

- 审计对象：库存标记为「已并入 main」的 30 个分支
- 核对方法：`git branch --merged main --format='%(refname:short)'` 输出与 30 个分支名逐一比对（只读查询）
- 执行时间：2026-12-26（converge-audit-wave1 / audit-02）

## 结果

- EXPECTED=30
- MERGED_MISSING=（空，无缺失分支）
- 判定：**PASS**

## 核对明细

| # | 分支名 | 在 `git branch --merged main` 输出中 |
|---|--------|--------------------------------------|
| 1 | agent/tool-fix | 是 |
| 2 | agent/verify-fix-guard | 是 |
| 3 | agent/verify-gate | 是 |
| 4 | apiarist/wt-22 | 是 |
| 5 | apiarist/wt-23 | 是 |
| 6 | apiarist/wt-24 | 是 |
| 7 | apiarist/wt-25 | 是 |
| 8 | codex/docs-baseline | 是 |
| 9 | refactor/K00 | 是 |
| 10 | refactor/K01 | 是 |
| 11 | refactor/K02 | 是 |
| 12 | refactor/K03 | 是 |
| 13 | refactor/K04 | 是 |
| 14 | refactor/K05 | 是 |
| 15 | refactor/K06 | 是 |
| 16 | refactor/K07 | 是 |
| 17 | refactor/K08 | 是 |
| 18 | refactor/K09 | 是 |
| 19 | refactor/O21-intake | 是 |
| 20 | refactor/O21-native | 是 |
| 21 | refactor/V2-01-02-baseline | 是 |
| 22 | refactor/V2-01-readonly-intake | 是 |
| 23 | refactor/V2-01-registration | 是 |
| 24 | refactor/V2-09-inbox | 是 |
| 25 | refactor/V2-09-live | 是 |
| 26 | refactor/V2-09-native | 是 |
| 27 | refactor/V2-09-reshape | 是 |
| 28 | refactor/kn-tree-docs | 是 |
| 29 | refactor/ui-design-v2 | 是 |
| 30 | refactor/windows-native | 是 |

## 原始命令输出

```
EXPECTED=30 MERGED_MISSING=
```

退出码 0，stdout 无缺失分支，符合验收条件（EXPECTED=30 且 MERGED_MISSING 为空 → PASS）。