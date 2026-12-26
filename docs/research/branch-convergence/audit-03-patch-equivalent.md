# audit-03：补丁等价核对（apiarist/wt-32..46）

## 目标
核对 15 个 `apiarist/wt-32`..`apiarist/wt-46` 分支的独有提交补丁都等价于 main 已有提交：
`git cherry main <branch>` 输出非空且全部以 `-` 开头（无 `+` 行）。

## 执行方式
只读 git 查询命令（PowerShell，timeout_secs=60），逐分支执行 `git cherry main <branch>`，
统计输出行数与以 `+` 开头的行数；行数为 0 或存在 `+` 行即判为异常分支。

## 结果
- EXPECTED=15
- BAD=（空，无异常分支）

run_script 原始输出：

```
EXPECTED=15 BAD=
```

## 判定
**PASS** —— 15 个分支全部满足：`git cherry main <branch>` 输出非空且全部以 `-` 开头，
即各分支独有提交的补丁均等价于 main 上已有提交。

## 备注
- 本卡仅执行上述核对，未做其他检查；未修改任何源码文件。
- 仅新建本文件 `docs/research/branch-convergence/audit-03-patch-equivalent.md`。