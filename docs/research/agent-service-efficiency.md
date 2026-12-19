# 对外 Agent 服务成本与效率对照实验（需求 §14）

日期：2026-12-19。环境：Windows 本机；仓库 `D:\codes\apiarist`（未 commit，工作区改动）。
数据：独立数据目录 `C:\Users\dev\AppData\Local\apiarist\data-orch-20261219` 的真实 `apiarist serve` 内核；本地模型 `local-lan`（`http://172.20.1.58:8000/v1`）的 `qwen3.8-27b`；外部服务策略文件在仓库外 `C:\Users\dev\AppData\Local\apiarist\remediation-2026-12-19\efficiency-policy.toml`。
**口径声明**：本实验没有真实云端模型 API，不含付费 token 账单数据。A 只量「外部若自行读材料」的文本体积并用简单公式估算 token；B/C 的本地模型用量是内核 evidence 里的**真实 usage**（`task_result.metrics`），外部面传输量是 CLI 真实收发 JSON 的 UTF-8 字节数。

## 1. 对照设计

任务（同题）：「阅读 `workflow.rs` 与 `workflow_parse.rs`，用不超过 250 字中文列出 `apiarist_task_submit` 的校验顺序（编号）和可能返回的错误码，只输出文字、不要写文件。」

| 臂 | 做法 | 外部 Agent 需持有的材料 | 测量项 |
|---|---|---|---|
| A（外部直读基线，静态测量） | 外部 Agent 自行读取源码/文档交给外部模型分析 | `workflow.rs` 11,731 B + `workflow_parse.rs` 10,201 B + `schemas.rs` 13,332 B + `agent-service-contract.md` 23,586 B = **58,850 B（46,050 字符，估算 ≈15,694 tokens）**；只算两份源码也要 **21,932 B（估算 ≈5,655 tokens）** | 材料体积与估算 token |
| B（走 apiarist 外部服务，实测） | `apiarist agent call apiarist_task_submit` 提交单任务（`model=qwen3.8-27b`、`localOnly=true`、`allowExplicitModel=true`）→ 轮询 `apiarist_task_status` → `apiarist_task_result` | 只发一个 ~490 B 的 JSON 请求；不把源码交给外部；执行在本地模型侧 | 外部面字节数；本地真实 usage/metrics；耗时；状态 |
| C（外部最小消费，实测字节数） | 同 B，但外部只取结果里的 `claim + metrics`（417 B），不消费 `artifacts` 全文与 evidence 明细 | ≈490 B 请求 + 417 B 结果 ≈ **907 B** | 外部需消费的最小体积 |

## 2. 原始测量数据

### A：材料体积（仓库内真实文件）

| 文件 | 字节 | 字符 | 估算 tokens（CJK 1/字 + 其他 0.25/字） |
|---|---:|---:|---:|
| `crates/apiarist-core/src/agent_service/workflow.rs` | 11,731 | 10,377 | 3,047 |
| `crates/apiarist-core/src/agent_service/workflow_parse.rs` | 10,201 | 9,601 | 2,608 |
| `crates/apiarist-core/src/agent_service/schemas.rs` | 13,332 | 11,876 | 3,467 |
| `docs/design/agent-service-contract.md` | 23,586 | 14,196 | 6,572 |
| **合计** | **58,850** | **46,050** | **15,694** |

（估算公式是粗略口径：`CJK 字符数 + 其他字符数 / 4`，不等于任何真实 tokenizer 的计费值。）

### B：经外部服务的真实本地执行

- 提交：`eff-20261219-001` → `workflowId=bd0f42e9-62e7-4d27-9431-10ecf6190c9a`、`taskId=92e2978a-12a5-411b-85e6-1714f788cfce`；`apiarist_task_submit` 请求 490 B，回执 493 B。
- 终态：`status=verified`、`verdict=verified`、`workflowTerminal=true`（轮询约 31 s 结束；含模型执行与核对）。
- `apiarist_task_status` 响应 679 B；`apiarist_task_result` 响应 2,519 B（含 claim、artifacts 全文、evidence、metrics）。
- **真实本地模型 usage（来自 `task_result.metrics`，由内核 evidence 的 `data.usage` 聚合）**：

| 字段 | 值 |
|---|---|
| `attempts` / `retries` | 1 / 0 |
| `modelCalls` / `localModelCalls` | 1 / 1 |
| `inputTokens`（prompt_tokens） | 11,583（含 cached 2,048） |
| `outputTokens`（completion_tokens） | 3,621（含 reasoning_tokens 3,265） |
| `totalTokens` | 15,204 |
| `elapsedMs` | 52,262 |
| `verificationTokens` | `"unknown"`（内核 evidence 无单独核对 token 字段，不伪造 0） |

- 内容脱敏核对：`evidence` 中无 `workerSessionId`/`sessionId`/`parentSessionId`/`endpoint` 字段；`claim`/`artifacts` 未见本地绝对路径。
- 说明：模型答案仅作为「本地执行成功产出」证据（内容未逐条采信）。

### C：外部最小消费体积

- `claim + metrics` 紧凑 JSON = **417 B**；外部侧需读入的总量 ≈ 490 + 417 = **907 B**（不计状态轮询；每次轮询响应 679 B）。

## 3. 对照汇总

| 指标 | A 外部直读 | B 经 apiarist 服务（本地执行） | C 与 B 相同但外部只取 claim+metrics |
|---|---:|---:|---:|
| 外部 Agent 需读取/传输的材料 | 58,850 B（估算 ≈15,694 tok；仅源码 21,932 B ≈5,655 tok） | 请求 490 B + 回执 493 B + 状态 679 B + 结果 2,519 B = **4,181 B**（单轮求和；轮询会增加 679 B/次） | 请求 490 B + 回执 493 B + claim+metrics 417 B = **1,400 B**（加一次终态状态 679 B 则 2,079 B） |
| 外部模型/本地模型 token 实际消耗 | 未知（需要真实外部模型与账单；静态估算 ≥5,655 tok 起） | **本地 15,204 tok**（11,583 in / 3,621 out，含思考 3,265）；外部模型 token = 0 | 本地同 B；外部仅需解析 ≈0.9 KB |
| 端到端耗时 | 不适用（未调用外部模型） | 模型执行 `elapsedMs`=52,262 ms；提交→终态约 31 s 轮询观测（此前已有部分执行时间） | 同 B |
| 结果可信度 | 取决于外部模型自述 | 内核 `verified` + evidence usage + 本地执行，无云端网络 | 同 B |

**结论**：
1. 外部 Agent 不必持有 58.9 KB 的源码/契约材料：走外部服务时一次完整「提交 + 一次状态 + 取结果」只有 4,181 B，外部侧材料体积下降约 **93%**；只消费 `claim+metrics` 时为 1,400–2,079 B（下降约 **96–98%**）。
2. 本地模型真实消耗 15,204 tokens / 52.3 s 完成该任务；由于本地 `qwen3.8-27b` 与假设的外部模型不同源，不能直接把 15,204 与 A 的估算 15,694 当「省 token」对比——可比的结论是**外部侧材料体积/需传文本显著变小，且 token 消耗落在本地并被 metrics 如实观测**。
3. C 需要发布知识投影（`knowledge_query`）才能进一步把「只传受控投影」作为独立臂实测；本轮隔离数据目录没有已发布知识投影，C 以「只取 claim+metrics」的最小消费口径给出实测字节数，未做知识投影臂。

## 4. 复现命令（本轮实际执行）

```powershell
$env:APIARIST_DATA_DIR = "C:\Users\dev\AppData\Local\apiarist\data-orch-20261219"
$policy = "C:\Users\dev\AppData\Local\apiarist\remediation-2026-12-19\efficiency-policy.toml"
# 1) 提交（stdin JSON；本实验请求体 490 B，requestId=eff-20261219-001）
Get-Content -Raw -Encoding UTF8 "...\eff-submit-request.json" | .\dist\apiarist-new.exe agent call apiarist_task_submit --json - --config $policy
# 2) 轮询（projectId + workflowId 必填）
.\dist\apiarist-new.exe agent call apiarist_task_status --json '{"projectId":"1738af47-c5d0-4f45-a7ed-907fd3daf3c2","workflowId":"bd0f42e9-62e7-4d27-9431-10ecf6190c9a"}' --config $policy
# 3) 结果（含 metrics 与脱敏后的 claim/evidence/artifacts）
.\dist\apiarist-new.exe agent call apiarist_task_result --json '{"projectId":"1738af47-c5d0-4f45-a7ed-907fd3daf3c2","workflowId":"bd0f42e9-62e7-4d27-9431-10ecf6190c9a"}' --config $policy
```

原始输出保存于 `target/remediation-2026-12-19/eff-submit-request.json`、`eff-submit-response.json`、`eff-final-status.json`、`eff-result.json`（构建目录，不提交）；外部策略文件与 journal 在仓库外 `C:\Users\dev\AppData\Local\apiarist\remediation-2026-12-19\`。

## 5. 局限

- 单任务、单次运行，无重复采样与置信区间；
- 本地模型 usage 含思考 token（reasoning_tokens 3,265），与外部模型不可直接同口径比较；
- A 的 token 数为估算，未接真实外部 tokenizer/账单；
- C 未做知识投影臂（隔离环境无已发布投影）；轮询次数由调用方策略决定，该部分字节会随轮询次数线性增加（每次 679 B）。