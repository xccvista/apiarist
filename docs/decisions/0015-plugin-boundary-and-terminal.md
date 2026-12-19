# ADR 0015 · 插件边界与终端入口

日期：2026-11-25 · 状态：`USER` 裁定（采纳 [R13](../research/open-items/R13-plugin-host-p1-p7.md) / [R14](../research/open-items/R14-ratatui.md) 的建议）

## 1. 背景

插件与能力边界文档 §6 留下 P1–P7 七个待裁定项；R14 评估是否保留 Ratatui。用户裁定「按照建议采纳」。

## 2. 裁定

### D1 P1 总边界

采纳「内核权威不可插拔 / 业务可变层插件化」。会话状态、权限判定、写意图仲裁、审计、资产执行、ACP 单通道不开放给插件。

### D2 P2 视图模块化

采用**抽屉式收敛**：会话主视图 + 治理抽屉 + 透镜；插件只能注册到稳定插槽，不得新增一级导航。落地依赖 GPUI 模块边界实测（R1 G2）。

### D3 P3 L0 声明式插件

启动 L0，但限定为**纯数据规则**（`plugin.toml` / `policy.toml`）：保留 glob、引用信号、归档期、视图可见性、主题、检索白名单、SOP 模板。不做条件表达式、循环或外部调用；越权规则拒绝加载并写审计。

### D4 P4 L1 WASM

**暂不启动**。等 OS 沙箱与真实三方插件需求出现后再评估；在此之前不引入 wasmtime 依赖。

### D5 P5 能力覆盖

**不允许**插件覆盖内核能力。收编（内置化）是单向的：插件能力成熟后并入内核，插件停止独立加载。

### D6 P6 交付链路

做成**横切透镜**，不做独立一级视图；入口挂在会话 / 项目工作区。

### D7 P7 定时与 goose

定时 / 调度归入编排域（需求 §10.8 已定型），不作为插件能力；**不复用 goose 源码**（ADR 0003 只读参考不变）。

### D8 Ratatui

**不保留、不新建** TUI。无 GUI 场景用 CLI 兜底，并把投入放在 CLI 可用性：
`session list` / `session show`、`chat --session` 续聊、非交互授权策略（`--deny-by-default`）。

## 3. 未随本 ADR 关闭的项

- L0 规则 schema 的字段集合与版本迁移策略。
- 抽屉收敛的具体交互（GPUI 已按四类稳定插槽做只读纯文本渲染，交互细节仍待 R1 G2）。
- CLI 增强的范围与优先级（建议随 R2 一起做）。
- L1 WASM 的触发条件（真实需求 + 沙箱就绪）。

## 4. 影响

- [plugin-and-capability-boundary.md](../plugin-and-capability-boundary.md) §6 的 P1–P7 由 `OPEN` 转为已裁定。
- [product.md](../product.md) `OPEN` 只剩数值、Spec 存储、检查器契约与 GPUI G2。
- 插件实现不在当前批次；当前批次优先修 `revoke_session`、覆盖保护与 Linux 运行时。
