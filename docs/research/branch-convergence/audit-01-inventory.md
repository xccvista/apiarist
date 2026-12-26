# Audit-01 分支库存表完整性核对

- 核对对象：`docs/research/branch-convergence/inventory.tsv`
- 核对时间：2026-12-26（converge-audit-wave1 / audit-01）
- 核对方式：PowerShell 按制表符切列取第 2 列（branch），逐条 `git rev-parse --verify -q refs/heads/<branch>`

## 结果

ROWS=76
MISSING=4f3079e4f,5655407db,18a71c58f,70e14715b,3c8b0c1ef,bbace8884,65dd61b23,a90a601b1,6b960fdd6,28d6f5b04,51956a0db,28d6f5b04,dec9b7eb9

**结论：FAIL**

## 差异明细

- 行数：ROWS=76，满足 76 条数据行要求（文件共 77 行 = 1 表头 + 76 数据行）。
- 分支存在性：63/76 条分支在 `refs/heads` 中存在；13 条（去重后 12 个值）不存在。
- 缺失项全部集中在第 36–48 行（V2-03 系列，apiarist/wt-1 ~ wt-13）。这些行的第 2 列不是分支名而是 commit hash，且列数不齐（NCOLS=3 或 4，表头为 5 列），说明这些行缺少 `branch` 列或列错位。

| 行号 | 第 2 列实际值（应为分支名） | 列数 | 备注 |
|---|---|---|---|
| 36 | 4f3079e4f | 4 | V2-03 簇 apiarist/wt-1 |
| 37 | 5655407db | 4 | V2-03 簇 apiarist/wt-10 |
| 38 | 18a71c58f | 3 | V2-03 簇 apiarist/wt-11 |
| 39 | 70e14715b | 4 | V2-03 簇 apiarist/wt-12 |
| 40 | 3c8b0c1ef | 4 | V2-03 簇 apiarist/wt-13 |
| 41 | bbace8884 | 4 | V2-03 簇 apiarist/wt-2 |
| 42 | 65dd61b23 | 4 | V2-03 簇 apiarist/wt-3 |
| 43 | a90a601b1 | 4 | V2-03 簇 apiarist/wt-4 |
| 44 | 6b960fdd6 | 4 | V2-03 簇 apiarist/wt-5 |
| 45 | 28d6f5b04 | 3 | V2-03 簇 apiarist/wt-6 |
| 46 | 51956a0db | 4 | V2-03 簇 apiarist/wt-7 |
| 47 | 28d6f5b04 | 3 | V2-03 簇 apiarist/wt-8（与第 45 行同 hash） |
| 48 | dec9b7eb9 | 4 | V2-03 簇 apiarist/wt-9 |

## 判定依据

验收要求：ROWS=76 且 MISSING 为空才写 PASS。本次 ROWS=76 但 MISSING 非空（13 项），故判定 FAIL。

## 备注

- 本卡仅核对，未修改 inventory.tsv。
- 第 36–48 行疑似为「V2-03 簇」记录，其分支名信息可能整体左移一列（第 1 列 group 值形如 "V2-03 簇 apiarist/wt-N"），需上游修表后复核。