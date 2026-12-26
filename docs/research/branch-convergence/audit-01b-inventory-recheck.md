# audit-01b：分支库存表完整性复核（修正切列口径）

## 背景与目的

上一张 audit-01 用脚本解析 `docs/research/branch-convergence/inventory.tsv` 得到 MISSING=13 并判 FAIL；
主 agent 用 Python csv 复核确认该表 76 数据行、每行 5 列、全部 76 个分支都存在，
推断上一卡可能是 PowerShell 制表符转义/切列写法出错。

本卡改用不依赖转义符的 `Import-Csv -Delimiter ([char]9)` 重新核对，
以修正 audit-01 的切列口径。

## 核对方法

在工作目录执行 PowerShell（timeout_secs=60）：

```powershell
$rows = Import-Csv -Path docs/research/branch-convergence/inventory.tsv -Delimiter ([char]9)
Write-Host "COLS=$($rows[0].PSObject.Properties.Name -join ',')"
Write-Host "ROWS=$($rows.Count)"
$missing = @()
$empty = @()
$i = 0
foreach ($r in $rows) {
  $i++
  if (-not $r.branch) { $empty += $i }
  else {
    git rev-parse --verify -q ("refs/heads/" + $r.branch) *> $null
    if ($LASTEXITCODE -ne 0) { $missing += $r.branch }
  }
}
Write-Host "EMPTY=$($empty -join ',')"
Write-Host "MISSING=$($missing -join ',')"
```

## 核对结果（run_script 实际输出）

| 项 | 值 | 验收要求 | 结论 |
|---|---|---|---|
| COLS | `group,branch,tip,disposition,evidence` | `group,branch,tip,disposition,evidence` | 一致 |
| ROWS | `76` | `76` | 一致 |
| EMPTY | （空） | 为空 | 一致 |
| MISSING | （空） | 为空 | 一致 |

原始输出：

```
COLS=group,branch,tip,disposition,evidence
ROWS=76
EMPTY=
MISSING=
```

## 判定

**PASS**

- 表头 5 列与预期完全一致，`Import-Csv -Delimiter ([char]9)` 正确切列。
- 数据行 76 条，与预期一致。
- 无空 branch 字段（EMPTY 为空）。
- 全部 76 个分支在本地 refs/heads 中均存在（MISSING 为空）。

## 对 audit-01 历史结论的更正

audit-01 判 FAIL（MISSING=13）的结论**予以更正为 PASS**。
其失败源于脚本对制表符的转义/切列写法出错，导致列错位、分支名解析失败，
并非库存表本身缺行或分支缺失。本卡用 `Import-Csv -Delimiter ([char]9)`
复核确认：inventory.tsv 完整、76 个分支全部存在。