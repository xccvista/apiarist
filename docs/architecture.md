# 架构基线

本页描述职责、调用方向和故障边界。部署见[运行手册](operations.md)，方法与参数按[集成指南](integration/README.md)及当前实现确认。历史选型、测试读数和目标不作为版本清单。

## 1. 分层

| 位置 | 持有 | 不应持有 |
|---|---|---|
| [apiarist-core](../crates/apiarist-core/)（L1 库） | 内核服务、模型适配、调度、授权、状态和审计，提供客户端适配 | 具体视图的布局和演示数据 |
| [apiarist-cli](../crates/apiarist-cli/) | `apiarist` 二进制，`serve` 启动内核；其他命令作为客户端 | 第二套业务模型或直接改库路径 |
| [apiarist-view](../crates/apiarist-view/)（L3） | 原生 GPUI 窗口、投影、选中对象、草稿与可恢复布局 | 授权裁决、并行调度、伪造业务终态 |

GUI 可复用已运行的内核，也可启动同目录子进程。**正常关窗只停自己拉起的内核**，不接管外部 `serve`。Windows Job Object 用于进程回收；不同平台强杀后的行为要分别验证，不能推导工具已被沙箱隔离。见 [ADR 0007](decisions/0007-view-kernel-lifecycle.md)。

## 2. 通信与协议

本机客户端 → loopback WebSocket → JSON-RPC 请求与事件 → 内核分发 → 领域服务。先握手再发请求；连接文件只供本机授权用户使用。CLI 和 GPUI 共用协议，不另设网页服务或第二套业务 API。断线后按游标补事件，无法续接则重取快照；旧批准不能重放。

## 2.1 模型侧契约层

模型端点独立于客户端协议。OpenAI 兼容只说明请求形态，不保证工具、视觉和上下文能力。常规轮统一走 `agent/turn.rs::run_turn`，主会话和 worker 通过策略与请求适配，见 [ADR 0020](decisions/0020-agent-execution-api.md)。模型选择、可用工具、单次授权分别判定，不能相互替代。

## 3. 数据契约

SQLite 保存业务账本，项目文件和交付物仍在文件系统。内核负责迁移、事务和写入；视图以 ID 和事件游标追踪，不把当前选中项当作历史归属。状态库版本看当前迁移链，备份与敏感字段边界按 [ADR 0016](decisions/0016-data-governance-audit-encryption-backup.md)。导出前核对范围和脱敏。

## 4. 会话工作区与写入仲裁

受控文件工具先判路径和会话边界，再做授权、写意图、覆盖保护及审计。其他会话目录不能靠用户批准放行。脚本或外部 MCP 进程的实际系统权限可能更大，见[安全边界](security.md)。

### 4.1 执行与验收

会话输入 → 上下文装配 → 模型轮次 → 工具请求与策略判定 → 结果回灌 → 记录结果。编排在此基础上组织依赖、租约、事件、交付与核对。任务有交付文件不等于通过验收，批准合并也不等于 Git 已成功合并；按 [ADR 0019](decisions/0019-worktree-multi-agent-collaboration.md) 核对最终结果。

## 5. 领域端点

项目限定会话、资产、知识与编排范围。行业包提供带修订的规则；知识源、裁决、只读快照分开；能力声明不持有任意写句柄。新增动作先确认领域所有者、权限、失败结果、重试与事件回读。见[开发指南 §9](requirements/development-guide.md) 和[技术索引](design/tech/README.md)。

## 6. 依赖与版本

看 [Cargo.toml](../Cargo.toml)、各 crate 清单及 [Cargo.lock](../Cargo.lock)。平台入口与打包策略见 [ADR 0023](decisions/0023-portable-portal-form.md)，不把 Ubuntu 与 Windows 的验证结果混用。

## 7. 低占用的工程手段

按需打开 GUI，重连补增量，避免重复装配和无界加载。性能验收记录平台、样本、工作负载、峰值和基线；提交门禁看 [AGENTS](../AGENTS.md)，不能凭目标设备内存反推出产品上限。

## 8. 改判条件与退出通道

更换视图、协议、存储、默认能力或平台前，明确兼容、回退、数据迁移与验收证据；先更改相应 ADR，不通过原型暗改。

## 9. UNKNOWN

OS 隔离、跨平台异常退出、长会话与大数据量渲染、项目级能力覆盖、Spec 模板等问题按开发指南 §10 跟踪。

## 10. 关联

[产品](product.md) · [原生 UI](requirements/ui-specification.md) · [V2 目标](requirements/ui-v2-contract.md) · [协作](../CONTRIBUTING.md)
