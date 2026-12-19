---
name: apiarist-knowledge-query
description: 使用 apiarist_knowledge_query 只读查询 apiarist 中策略允许节点的当前已发布知识投影（projectId/specId/state/nodes/sentences/gaps/maxBytes/truncated/returnedBytes）。当需要调用 apiarist_knowledge_query、读取项目 Spec 的授权知识、处理 KNOWLEDGE_UNAVAILABLE、nodeIds/maxBytes 限制或确认知识是否已撤回时按需加载；不用于提交知识候选或修改发布。
---

# apiarist_knowledge_query · 查询授权知识投影

> 工具名：`apiarist_knowledge_query`；需策略开启 `allowKnowledgeQuery`。通用入口、信封与安全红线见 [apiarist-usage](../apiarist-usage/SKILL.md)。

## 调用

必填：`projectId`、`specId`。可选：`nodeIds`（非空数组，必须是策略 `knowledge.externalSpecs` 授权节点的子集）、`maxBytes`（≥256 且不超过策略 `knowledge.maxBytes`，默认上限 32000）。

```powershell
apiarist agent call apiarist_knowledge_query --json '{"projectId":"<pid>","specId":"<spec-id>"}' --config <策略.toml>
```

MCP：调用工具 `apiarist_knowledge_query`。

## 返回与边界

```json
{
  "projectId": "p1", "specId": "s1", "state": "current",
  "nodes": [{"id":"n1","title":"接口约束"}],
  "sentences": [{"id":"s1","node":"n1","aspect":"format","value":"format",
                 "text":"接口必须返回 JSON","limits":"仅限已授权项目","kind":"fact"}],
  "gaps": ["n1"], "truncated": false, "returnedBytes": 123, "maxBytes": 32000
}
```

- 只返回策略允许对外节点的**当前已发布**句子；不含 origins、proof、sources、hash 或材料路径。不要尝试从其他工具拼凑被隐藏字段。
- `state` 为当前投影状态（如 `current`）；非 `current` 时 `nodes` / `sentences` / `gaps` 为空，表示当前无可用投影，不要据此断言节点没有知识，应告知用户等待或检查发布。
- `nodes` 仅含授权节点 `{id,title}`；`gaps` 是授权范围内的当前目录缺口节点。
- `returnedBytes` 是**含自身在内**的整个响应序列化体积，`maxBytes` 是本次生效上限并约束整个响应而非仅句子数组；`truncated=true` 表示预算裁剪，未返回内容不能臆测，可缩小 `nodeIds` 或分批查询。
- 已撤回发布/被替换的旧句会立即从当前查询与后续授权中消失；不要缓存旧结论当作当前事实。
- 外部 Agent 要「带知识执行任务」时不能用查询结果冒充授权，必须在 `apiarist_task_submit` 使用策略登记过的 `knowledgeRef`（v1 限制见 task-submit skill）；要贡献新结论走 [apiarist-knowledge-propose](../apiarist-knowledge-propose/SKILL.md)。

## 错误处理

- `POLICY_DENIED`：能力未开启，或项目/需求/`nodeIds` 超出授权范围；不要伪造节点或重试越权查询。
- `KNOWLEDGE_UNAVAILABLE`：无当前发布、授权节点无有效句子或 Grant/接收端绑定失败；向用户说明并确认是否有新发布，不要当空知识静默继续。
- `INVALID_ARGUMENT`：`nodeIds` 为空数组、`maxBytes` 越界、空串或未知字段；修正参数。
- `NOT_FOUND`：项目/需求不可见或不存在；不要跨项目探测。
- `KERNEL_UNAVAILABLE` / `KERNEL_ERROR`：内核异常；不循环重试，读 message 与本地日志。

## 参考

- [对外 Agent 服务契约 §2.4](../../../docs/design/agent-service-contract.md)
- [外部 Agent 使用说明 §2](../../../docs/design/agent-service-usage.md)
- [策略示例（externalSpecs）](../../../docs/examples/agent-service.toml)