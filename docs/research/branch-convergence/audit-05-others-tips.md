# audit-05-others-tips

## 目标
核对除已并入 main / 补丁等价 / V2-03 簇之外 15 个分支的 tip 短哈希（9 位）与库存表一致。

## 方法
在工作区执行只读 git 查询（PowerShell）：对每个分支执行 `git rev-parse --short=9 <branch>`，与库存表期望值逐一比对。

## 结果
- run_script 输出：`EXPECTED=15 BAD=`（BAD 为空）
- 判定：**PASS**

## 明细（分支 = 期望 tip = 实际 tip，全部一致）
| 分支 | 期望 tip | 实际 tip | 结果 |
|---|---|---|---|
| agent/nano-simplify | 51c0eb756 | 51c0eb756 | OK |
| apiarist/wt-14 | 25653e6bf | 25653e6bf | OK |
| apiarist/wt-15 | bb772c1b0 | bb772c1b0 | OK |
| apiarist/wt-16 | eb179cbdc | eb179cbdc | OK |
| apiarist/wt-17 | d01e6115b | d01e6115b | OK |
| apiarist/wt-18 | 8e3233f5c | 8e3233f5c | OK |
| apiarist/wt-19 | 6d54bd145 | 6d54bd145 | OK |
| apiarist/wt-20 | 1113398e0 | 1113398e0 | OK |
| apiarist/wt-21 | 5f7256ba2 | 5f7256ba2 | OK |
| apiarist/wt-26 | a0f939c2c | a0f939c2c | OK |
| apiarist/wt-27 | da036bbae | da036bbae | OK |
| apiarist/wt-28 | 53ae15a1f | 53ae15a1f | OK |
| apiarist/wt-29 | 066d43d18 | 066d43d18 | OK |
| apiarist/wt-30 | d2fd60ef2 | d2fd60ef2 | OK |
| apiarist/wt-31 | b3a28d8c9 | b3a28d8c9 | OK |

EXPECTED=15，不一致分支：无。结论：PASS。