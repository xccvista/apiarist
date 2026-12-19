---
name: apiarist-knowledge-propose
description: 使用 apiarist_knowledge_propose 向 apiarist 提交知识草稿候选卡，等待本地用户裁定发布。当需要调用 apiarist_knowledge_propose、沉淀外部 Agent 结论、处理 requestId 幂等、CONFLICT、POLICY_DENIED 或判断候选是否已发布时按需加载；不用于查询知识投影或直接修改已发布结论/快照/裁决。
---

# apiarist_knowledge_propose · 提交知识候选

> 工具名：`apiarist_knowledge_propose`；需策略开启 `allowKnowledgePropose`。通用入口、信封与安全红线见 [apiarist-usage](../apiarist-usage/SKILL.md)。

## 调用

必填：`requestId`（1–128 字符）、`projectId`、`specId`、`title`（1–200 字符）、`body`（非空；≤策略 `maxProposeBytes`，默认 16384）。可选：`snapshotId`（省略时取本项目该需求最新快照）。

```powershell
apiarist agent call apiarist_knowledge_propose --json '{"requestId":"kp-001","projectId":"<pid>","specId":"<spec-id>","title":"补充接口约束","body":"候选正文……"}' --config <策略.toml>
```

MCP：调用工具 `apiarist_knowledge_propose`。

## 返回与边界

- 返回 `projectId`、`specId`、`snapshotId`、`candidateId`、`status`、`requiresReview`、`note`。
- **只会创建 `draft` 草稿候选卡**；不修改已发布结论、快照或裁决，也不会自动进入当前知识树。候选必须由本地用户在内核/桌面端裁定发布。
- 外部 Agent 不能声称「已发布」「已生效」；只能报告已创建候选与 `candidateId`、等待本地用户裁定。`requiresReview` 按候选卡发现时的实际状态计算（仅 `status == draft` 为 true）；`requiresReview=false` 只是表示该卡已不是草稿（可能已 finalized/conflict/unknown），不代表已发布，按返回的 `status` 如实说明。
- 不要伪造节点、Grant、快照或来源；`snapshotId` 省略时由服务按本项目该需求最新快照处理。
- 提交前可先用 [apiarist-knowledge-query](../apiarist-knowledge-query/SKILL.md) 确认当前已发布内容。

## 幂等与错误

- 同一贡献意图重试复用**同一 requestId 与完全相同请求体**（含 `title`、`body`、`snapshotId`）；同 requestId 同体返回同一候选，不同请求体返回 `CONFLICT`（需新 requestId）。
- 候选掉电/响应丢失后，同 requestId 重放会按 provenance 找回已建候选（包括已被裁定为 finalized/conflict/unknown 的卡），不会重复建卡；匹配到多张时返回 `CONFLICT` 要求人工核对。
- `IDEMPOTENCY_IN_PROGRESS`：退避后用同 requestId 重试，不要并发换键。
- `KERNEL_UNAVAILABLE` / `KERNEL_ERROR`：结果未知时保留 pending 供同键重放恢复，不要换新 requestId 重建；若多次仍失败报告用户。
- `POLICY_DENIED` / `INVALID_ARGUMENT`：不重试；按 message 修正或请本地用户开放策略/调整超长正文。
- `NOT_FOUND`：项目/需求/快照不可见或不存在；不要跨项目探测。
- 局限：内核没有单卡删除接口；若候选随项目数据被整体清除，恢复查不到且超过陈旧期后可能重新建卡。

## 下一步

- 等待本地用户裁定发布；之后可用 [apiarist-knowledge-query](../apiarist-knowledge-query/SKILL.md) 核对当前投影是否已包含新结论。

## 参考

- [对外 Agent 服务契约 §2.5](../../../docs/design/agent-service-contract.md)
- [外部 Agent 使用说明 §2](../../../docs/design/agent-service-usage.md)
- [策略示例（grants / maxProposeBytes）](../../../docs/examples/agent-service.toml)