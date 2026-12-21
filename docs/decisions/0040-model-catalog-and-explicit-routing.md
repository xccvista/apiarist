# ADR 0040 模型目录、显式路由与规则化并发约束

- 状态：已接受（2026-12-21）
- 修订：[ADR 0035](0035-local-model-fleet-wave-concurrency.md) 中「固定 8 并发 / 按 `base_url` 互斥」的实现细节（语义保留并通用化）；补充 [ADR 0032](0032-external-agent-service.md) 的 `apiarist_models` 契约
- 相关：`crates/apiarist-core/src/catalog.rs`、`state/model_catalog*.rs`、`models/routing.rs`、`provider/inference_gate.rs`、`agent_service/inspect_catalog*.rs`

## 背景

内网模型服务会频繁变更部署：旧模型下线、新模型上线、端口/地址调整。2026-12-21 的真实样本：
`...:8000/v1/models` 实际只剩 `qwen4-35b-a3b-iq8r` 与 `nemochonk-nano`，`qwen3.8-27b` 已下线；
而 `apiarist.toml` 与状态库仍保留旧清单，未指定模型的任务会静默落到已下线的模型。

同时存在四个问题：

1. 配置里显式写了 `models` 时不再向 `/models` 对账，静态清单与部署现实脱节；
2. 下线模型仍出现在对外模型清单里，外部 Agent 会依据过时画像选型；
3. 并发上限硬编码（`FLEET_MAX_CONCURRENCY = 8`）且按部署软件的轮转语义写死，无法按模型声明真实并发；
4. 解析链找不到模型时静默回落到默认端点首模型，产生「以为选了 A 实际跑了 B」。

## 决策

### D1 模型目录是唯一真相源

- 新增 v45 表 `model_catalog`（`(endpoint_id, model)` 粒度，`status = active | retired`，观测 `meta`、策展 `profile`）与
  `model_catalog_changes`（只追加、`revision` 单调递增）。
- `/models` 是「当前部署了哪些模型」的事实源。启动加载配置时**无论配置是否写了 `models` 列表**都拉取 `/models` 对账；
  `models` 字段退化为旧式初始清单。`model check` / 会话预检走同一套对账。
- 发现失败（不可达、超时、空清单）不按「缺失」退役：保留现有 active 清单，只应用配置里的显式退役声明。
- 旧库兼容：目录为空时先把端点行 `models_json` 当作 active 导入，再与 `/models` 做 diff。
- 对账后把 active 模型名写回 `model_endpoints.models_json`，旧调用方仍读该字段。

### D2 退役即整条丢弃

- 下线模型不出现在对外 `models[]`，只允许出现在 `notices[]`，且**只带** `revision/kind/endpointId/model/replacedBy`
  五个字段，其它能力、画像、观测字段全部屏蔽，防止外部 Agent 对着过时画像产生幻觉。
- `replacedBy` 是一对多数组（一次切换可以是一个模型被两个模型替代）。
- 提交或执行引用退役模型：显式失败，错误码 `MODEL_RETIRED`，`details = { model, replacedBy }`；不静默换模。
- 配置声明 `retired = true` 的模型即使仍被 `/models` 返回也不会恢复为 active。
- 角色绑定悬空在 `roles[]` 中标记 `resolved: false, reason: "model_retired" | "model_not_found" | "unbound"`。

### D3 动态通知与配置热重载

- `_apiarist/model/list` 与 `apiarist_models` 返回 `catalogRevision` 与 `notices[]`（`model_added` / `model_retired` / `model_changed`）；
  `apiarist_models` 支持可选入参 `sinceRevision` 取增量。
- `apiarist_events` 支持可选入参 `afterRevision`（非负整数）：启用独立于项目事件 `seq` 的模型目录事件通道，
  在 `waitSeconds` 有界长轮询期间与项目事件一起等待，任一有新内容即返回。响应新增：
  `catalogRevision`、`modelEvents[]`、`modelCursor`、`modelHasMore`。事件类型为
  `model.added` / `model.retired` / `model.changed`，**只带** `revision/type/endpointId/model/replacedBy?`
  五个白名单字段（退役事件不携带画像、上下文窗口或任何观测字段）；`models.visibleEndpoints` 同时过滤模型事件，
  隐藏端点的通知只推进游标、不泄露名称。`limit` 与 `maxResultBytes` 触发裁剪时，`modelCursor` 只推进到真正交付的位置。
  未传 `afterRevision` 时响应形状保持不变。
- `_apiarist/config/reload`（内核 RPC，无参）热重载最新 `apiarist.toml`：按候选路径重新读取并校验 → 写端点/模型清单 →
  拉取 `/models` 对账并产生目录通知 → 更新并发与互斥规则、`default_model` → 整体替换 `EndpointCache` 的显式覆盖并清空探测缓存
  （`(端点, 模型)` 探测结果不绑定 `base_url`，换端口后必须重探）。响应返回 `path`、`previousRevision`、`catalogRevision`、
  `endpoints[]`（含 `baseUrl/discovered/revision/added/retired/changed/error?`）、`defaultRoute`、`warnings[]` 与
  `restartRequired`（`mcp`、`browser`、`compactThresholdPct` 仍需重启生效）。配置文件缺失或解析/校验失败时直接报错，
  不改动运行状态；`[[provider]]` 未列出的既有端点不会被删除（手动 `model add` 端点与配置端点共存）。
  单个端点发现失败沿用既有语义：保留现有 active 目录，仅应用显式退役声明，并在 `endpoints[].discovered=false` 与 `warnings[]` 明确报告。

### D4 模型级元数据与策展画像

- 观测事实来自 `/models`：`max_model_len` → `contextWindow`，`capabilities.image/tools/reasoning/reasoning_efforts`，
  `state`（`cold` / `resident`）。部署内部信息（显卡、槽位、权重、`owned_by`）不进目录。
- 策展画像来自仓库外 `apiarist.toml` 的 `[[provider.model]]`：`tags`、`use_cases`、`strengths`、`limits`、
  `recommended_roles`、`max_concurrency`、`context_window`、`vision`、`retired`、`replaced_by`。
  画像字段原样暴露给外部 Agent 做角色定位与任务选择；实测不可用的能力用显式覆盖（如 `vision = false`）。
- 上下文窗口与视觉能力缓存键从「端点」升级为 `(端点, 模型)`；覆盖优先级：模型级 > 端点级旧字段 > 探测缓存。

### D5 并发约束规则化

- 删除编译期常量 `FLEET_MAX_CONCURRENCY = 8`。规则来自配置：
  - `concurrency_group`（缺省 = 端点 id；把指向同一组资源的多个端点归并）；
  - `exclusive_model`（组内同一时刻是否只允许一个模型在途，缺省 `false`）；
  - `default_max_concurrency`（未声明模型的上限，缺省 `1`，保守串行）；
  - `[[provider.model]] max_concurrency`（每模型并发上限）。
- 闸门按并发组名分桶（未注册规则的 `base_url` 自成一组、上限 1）；部署名、部署软件与轮转方式不进代码与文档，
  只记录规则。DAG 波次纪律仍由派发层负责：对外 `models[]` 暴露 `maxConcurrency`、`exclusiveModel`、`concurrencyGroup`
  供调用方排布波次。

### D6 显式路由、无静默回落

- 配置新增顶层 `default_model`；默认路由 = 显式 `default_model`，未配置时取默认端点首个 active 模型。
- 解析链（内核 worker 与对外 Agent 服务同语义）：
  `tasks[].model` → 角色绑定模型 → 父会话模型 → 默认路由。
  前三级只要写了模型名，就必须命中当前 active 清单，否则报错（已下线带替代列表），**不再回落到下一级或默认端点首模型**。
- 默认路由不可用（`default_model` 指向不可用模型、默认端点无可用模型）也显式失败；`apiarist_models` 的
  `policyWarnings[]` 会提示默认路由缺失、默认端点非本地、角色绑定悬空等问题。

### D7 对外契约（向后兼容）

- `apiarist_models` 保留旧字段 `endpoints[]`、`defaultEndpointId`、`localOnlyReady`、`filtered`；
  新增 `catalogRevision`、`models[]`（仅 active，含 `state/contextWindow/vision/toolCalling/reasoning/reasoningEfforts/
  maxConcurrency/exclusiveModel/concurrencyGroup/capabilities{tags,useCases,strengths,limits}/recommendedRoles`）、
  `roles[]`、`defaultRoute`、`notices[]`、`policyWarnings[]`。
- 不返回 `base_url`、密钥引用、部署名或内核 token；`models.visibleEndpoints` 仍过滤端点、模型与通知。

## 配置示例

```toml
default_model = "qwen4-35b-a3b-iq8r"

[[provider]]
name = "local-lan"
base_url = "http://<host>:8000/v1"
concurrency_group = "lan-tuning"
exclusive_model = true
default_max_concurrency = 1

[[provider.model]]
name = "qwen4-35b-a3b-iq8r"
max_concurrency = 2
tags = ["review", "narrow-edit"]
use_cases = ["代码审阅", "窄范围修改"]
recommended_roles = ["review", "implement"]
```

旧模型下线时在配置里声明退役并给出替代：

```toml
[[provider.model]]
name = "qwen3.8-27b"
retired = true
replaced_by = ["qwen4-35b-a3b-iq8r", "nemochonk-nano"]
```

## 后果与边界

- 升级到 v45 后首次启动会对账并可能产生一批 `model_changed` 通知（旧库导入的模型观测从空补齐），属于预期。
- `default_model` 或角色绑定指向不可用模型时任务显式失败，需要运维更新配置/绑定，不再有隐式兜底。
- 未做：按任务需求的 `requires` 选择器；对外 `apiarist_models` 的 MCP 服务端主动 notification（当前模型事件推送走 `apiarist_events` 有界长轮询，外部 Agent 侧无需常驻连接）。