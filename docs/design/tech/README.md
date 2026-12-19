# 技术分册索引

## 1. 定位与效力

按领域查设计理由，不按旧批次顺序执行。先看[文档地图](../../README.md)、[当前架构](../../architecture.md)、[现行指南](../../requirements/development-guide.md)。分册保留写作时的上下文，代码路径和数值需要在目标提交复核。

## 2. 标记体系

FACT 是当时观察；DESIGN / TARGET 是设计；PARTIAL 为部分覆盖；OPEN / UNKNOWN 须裁定或补证；DEMO 只是示例。接口列表查[集成指南](../../integration/README.md)，UI 分[原生](../../requirements/ui-specification.md)和 [V2](../../requirements/ui-v2-contract.md)。

## 3. 文档地图

| 分册 | 校对依据或限制 |
|---|---|
| [01 · 进程与分层](01-architecture-overview.md) | 架构 §1 |
| [02 · 目录与依赖](02-code-structure.md) | 当前工作区与 Cargo 清单 |
| [03 · 线协议与方法](03-protocol-api.md) | 集成指南与 manifest |
| [04 · 运行时与取消](04-kernel-runtime.md) | ADR 0020 |
| [05 · 数据和迁移](05-data-model-storage.md) | 实际迁移与 ADR 0016 |
| [06 · 授权与风险](06-permission-security.md) | 安全基线与 NFR-S |
| [07 · 工具与 MCP](07-tools-and-mcp.md) | FR-CAP 与 ADR 0010 |
| [08 · 视图状态](08-view-architecture.md) | 原生界面基线；新目标另见 V2 |
| [09 · CLI 操作](09-cli-and-operations.md) | 当前 CLI --help 与运行手册 |
| [10 · 端到端流程](10-business-flows.md) | 开发指南 §6 |
| [11 · 领域模型](11-target-domain-architecture.md) | 现行 FR 与领域 ADR |
| [12 · 模式与边界](12-design-patterns.md) | AGENTS 的仓内规则 |
| [13 · 测试追溯](13-nfr-testing-traceability.md) | 开发指南 §7、§9 |
| [14 · 会话与上下文](14-conversation-domain.md) | FR-SESS、ADR 0014/0020 |
| [15 · 编排与事件](15-orchestration-domain.md) | FR-ORCH、ADR 0019/0022 |
| [16 · 知识裁决 W1](16-knowledge-verdict-w1.md) | FR-KN、ADR 0021 |
| [17 · W1 实施分解](17-knowledge-verdict-w1-impl-plan.md) | 历史计划，不是 W2 实现证据 |
| [18 · 当前知识树开发流程](18-knowledge-current-tree.md) | V2-09、ADR 0021/0024。按依赖拆卡，附 22 轮回放数据、异常与验收方法 |
| [19 · K01 工程决策](19-knowledge-k01.md) | V2-09、ADR 0025–0027。兼容矩阵、只读迁移预演、权限与恢复反例 |

## 4. 开发顺序

从目标行为、反例、所有权与现有接口开始。按[协作指南](../../../CONTRIBUTING.md)拆卡；涉及接口、表、状态机和授权的变化，先明确兼容与迁移，再回写对应分册。旧任务表不是需求源。

## 5. 通用约定

### 5.1 接口描述模板（JSON-RPC）

每个方法按下表描述，缺一不可：

| 项 | 说明 |
|---|---|
| `method` | 方法名（如 `session/prompt`） |
| 方向 | 客户端 → 内核请求 / 内核 → 客户端通知 |
| 入参 | JSON 字段、类型、必填性、取值范围、默认值 |
| 出参 | JSON 字段、类型、语义 |
| 错误 | 错误文本与触发条件（当前协议使用 `error.message` 文本，无稳定错误码枚举，见 03） |
| 幂等性 | 重复调用的后果 |
| 权限 | 是否需要握手 token / 会话归属 / 写意图 |
| 实现位置 | `文件 + 函数/分支` |

注明平台、版本、默认值与可配置范围；未知写 OPEN。使用仓内相对路径与稳定符号，不写机器绝对路径。新增决策进入 ADR，现行开放项维护在开发指南 §10，测试设计按 [Rust 测试规范](../rust-test-authoring-spec.md)。
