# ADR 0014 · 产品语义与生命周期基线（R7–R12）

日期：2026-11-25 · 状态：`USER` 裁定（采纳 [R7](../../research/open-items/R7-scheduled-industry-revision.md) – [R12](../../research/open-items/R12-multi-window-lifecycle.md) 的建议）

## 1. 背景

[R7–R12 调研](../../research/open-items/PLAN.md) 覆盖定时修订、项目归档、会话恢复、检查工具、需求链路与多窗口。用户裁定「按照建议采纳」，本节固化结论；仍缺实测或实现前置的项单独列出。

## 2. 裁定

### D1 定时触发的行业包修订

- **创建时固定修订 + 显式升级**；运行记录写 `used_rev`，升级写审计。
- 「自动跟随项目当前修订」为项目级 opt-in，默认关。
- 行业包被软删除 / 解绑 → 定时自动暂停并在收件箱产生 `notice`，不自动换包。

### D2 项目删除 / 归档

- **本期只实现归档**（可逆）；项目元数据删除不进入本期。
- 归档前置：无运行中会话、无未终态编排；动作只改 `projects.status` 并停止新建会话 / 定时。
- **任何项目级动作都不得移动或删除用户源码目录**；只处理 `data_dir` 内的数据。
- 若将来做删除：仅清元数据，审计事件永久保留（`project_id` 墓碑 + 名称快照）。

### D3 会话 / tab 跨重启恢复

- 视图态写 `data_dir/view-state.json`（带 `version`，读取失败即忽略）。
- 恢复：tab 列表（仅 session id）+ 激活项 + 窗口几何（含显示器与 scale）。
- 滚动只恢复活动会话一次；**输入草稿不恢复**。
- 启动时用内核 `session/list` 校验，剔除失效引用。

### D4 检查工具与跨模型比对

- 新增 `checker` 受限期执行类别：固定 cwd、只读输入 + 单一输出目录、无网络、超时与输出上限；**不复用 `exec` 的会话免问记忆**。
- 跨模型比对：**hunk 展示、claim 裁定**；一致 / 互补不打扰用户，仅冲突进收件箱；不自动合并代码。
- OS 沙箱缺位期间，UI 与文档必须标注「进程内约定级，不是 OS 隔离」。

### D5 需求链路 schema

- 三层：`specs` / `spec_revisions` / `spec_requirements` + `requirement_links` 引用 + append-only `chain_events` 投影。
- 段状态由内核统一判定并从事件重建；**不建第二套任务状态**，任务状态仍以 `tasks` 为准。
- 审计与链路通过 `source_ref` 互链，不复制敏感内容。

### D6 多窗口 / 多显示器

- **单视图进程多窗口**；关闭最后一个窗口才停内核。
- Linux 必须补父进程死亡兜底（`PR_SET_PDEATHSIG` 或等价），闭合 R2 的孤儿内核问题。
- 授权面板固定主窗口；主窗口关闭时转移。
- 第二个视图进程默认禁止；attach 仅作调试，且不管理内核生命周期。
- 窗口几何与显示器信息并入 `view-state.json`。

## 3. 未随本 ADR 关闭的项

- 数值：配额 / 保留期 / 回收窗口 / lease 时长 / 批量阈值（沿用 ADR 0013 的观测路径）。
- Spec 权威存储（文件 vs 状态库）与 claim / unknown / RTM 归属。
- GPUI 多窗口在 Wayland 下的行为，需 R1 G2 追加用例实测。
- `checker` 输出契约 schema 与 verdict 枚举。

## 4. 影响

- [product.md](../product.md) `OPEN` 收窄为「插件宿主 / Ratatui / 数值 / Spec 存储」。
- [README](../README.md) 的「部分收敛 / 仍需裁定」同步。
- 实现顺序：R9/R12 共用视图态文件；R10 依赖 R2 修复命令执行；R11 随 R3 建表。
