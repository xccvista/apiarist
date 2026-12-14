# apiarist V0 基线：范围、架构与功能需求

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](README.md)。

日期：2026-11-09 · 状态：**代理设计稿**（`DESIGN`，非产品裁定）· V0 范围建议需用户确认
**实施状态**：V0 已按本文档实现并实机跑通三个验收场景 → 见 [第 10 节](#10-实现状态与实测结果) 与 [实机证据包](research/probes/2026-11-09-v0/INDEX.md)
关联：[blueprint.md](blueprint.md) · [architecture.md](architecture.md) · [product.md](product.md) · [ADR 0003](decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](decisions/0004-session-workspace-and-asset-governance.md) · [ADR 0011](decisions/0011-skill-spec-plugin-scope.md) · [goose 源码导读](research/goose-source/INDEX.md)

---

## 0. 一句话

**V0 = 一个人能在本机跑起来、能对话、能换模型、重启后能接着聊的最小组件。**

V0 不碰治理、不碰工具、不碰 GUI。它只验证一件事：**内核的骨架、状态、模型接入这三块能不能立住**。立住了，后面所有功能才有挂载点。

---

## 1. V0 范围

### 1.1 在范围内（in scope）

| # | 范围项 | 一句话 |
|---|---|---|
| 1 | **会话** | 创建、结束、列出、查看单个 |
| 2 | **会话管理** | 消息持久化、加载历史继续聊、会话命名、会话绑定模型 |
| 3 | **模型管理** | 配置模型端点（OpenAI 兼容）、存凭证、列模型、切模型、连通性校验、设默认 |
| 4 | **上下文与模型调用** | 按 **OpenAI 兼容 chat completions**（`/v1/chat/completions`，SSE 流式）接模型；system/user/assistant 轮次映射；错误分类与回灌 |
| 5 | **最小内核** | 常驻进程、单状态库、单实例、loopback 通道、结构化日志、优雅退出 |

### 1.2 明确不做（V0 out of scope）

> 这份清单的作用是**防止范围蔓延**。每一条都注明在哪个版本回来。

| 不做项 | 回来版本 | 依据 |
|---|---|---|
| 工具执行、审批、决策收件箱 | V2 | 依赖写面与仲裁设计 |
| 写面收敛、写意图仲裁、跨会话禁写 | V1 | ADR 0004 D1–D2 |
| 资产生命周期（scratch/artifact/冷归档/回收区） | V1 | ADR 0004 D3–D4 |
| OS 级沙箱 | V4 | ADR 0004 第 5 节（兜底，不占主预算） |
| 原生 GUI 视图（GPUI + GPUI Kit） | V3 | ADR 0005 |
| L2 托盘 | V3 | [architecture.md](architecture.md) 第 1 节 |
| MCP 工具接入 | V1（已落地） | [ADR 0010](decisions/0010-mcp-client-integration.md) |
| 插件 / Skill / Spec / 文本资产编辑 | 待排期 | [ADR 0011](decisions/0011-skill-spec-plugin-scope.md)；Skill / Spec / 插件仍未实现 |
| recipes / 调度 | V4 | 非目标 |
| 受控检索代理、联网 | V4 | [security.md](security.md) 第 7 节 |
| 多 agent 并行、子代理 | V5 | U5 |
| 上下文压缩与预算 | V2 | C 轴 |
| 遥测、自动更新、多平台、模型目录在线刷新 | 不做 | 非目标 |
| 视图侧的不可信文本渲染加固 | V3 | [security.md](security.md) 第 6 节 |

### 1.3 关于 V0 的客户端形态（**临时，不是改裁定**）

V0 只有一个命令行客户端（`apiarist`），作为**开发与验证入口**：

- 它**不改变** U8「最终形态为原生 GUI，不做浏览器 / WebView / Electron」的裁定；
- 它**不代替** L3 视图，V3 落地后 CLI 降级为调试与应急入口（Ratatui 是否保留仍 `OPEN`）；
- 它与内核之间走**同一条 loopback 通道**，与 V3 视图**同协议**，因此 V0 写的端点与协议在 V3 直接复用。

---

## 2. V0 验收场景（三个，先跑通这三个）

| 场景 | 步骤 | 期望结果（可测） |
|---|---|---|
| **S1 首次对话** | 启动内核 → 新建会话 → 输入一句话 → 得到回复 | 回复是流式逐字返回；消息落库；会话出现在列表里 |
| **S2 换模型继续** | 会话中切到另一个模型 → 再问一句 | 新请求打到新模型；会话历史不变；上下文里保留上一轮 assistant 内容 |
| **S3 重启续聊** | 关掉内核 → 重启 → 列出历史会话 → 打开一个 → 继续问 | 历史消息完整可见；新消息接在后面；上下文包含历史轮次 |

> 这三个场景是 V0 的**全部**验收口径。任何功能如果不能让这三个场景更接近完成，就不进 V0。

---

## 3. V0 架构

### 3.1 组件图

```mermaid
flowchart LR
  subgraph CLI["apiarist CLI（临时客户端）"]
    C1["新会话 / 发送 / 列会话 / 切模型"]
  end

  subgraph CORE["apiarist-core（常驻内核进程）"]
    direction TB
    E["端点层<br/>ACP 兼容子集 + _apiarist 扩展"]
    S["会话服务<br/>创建 / 列表 / 命名 / 绑定模型"]
    M["模型管理<br/>端点配置 / 凭证 / 清单 / 切换 / 校验"]
    X["上下文服务<br/>轮次映射 / 限长 / 组装请求"]
    P["模型客户端<br/>OpenAI 兼容 SSE 流式"]
    D[("状态库<br/>sessions / messages / model_endpoints")]
    E --> S
    E --> M
    S --> X
    X --> P
    S --> D
    M --> D
  end

  CLI -- "JSON-RPC over loopback WS" --> E
  P -- "HTTPS /v1/chat/completions" --> R["远端模型服务"]
```

### 3.2 进程与通道

| 项 | V0 取值 |
|---|---|
| 进程 | 单进程常驻内核 + CLI 客户端（CLI 是短连接客户端，不常驻） |
| 通道 | `127.0.0.1` 随机端口 + **JSON-RPC over WebSocket**（方法名沿用 ACP 命名，避免 V3 返工） |
| 认证 | 内核启动生成一次性 token，写入仅当前用户可读的本地文件；客户端读取后握手携带（**不信任来源进程，只认 token**） |
| 并发 | 单内核实例；单实例锁；CLI 可多开，连同一内核 |
| 日志 | 结构化 JSON 行日志到内核数据目录；token 与密钥**只记占位符** |

### 3.3 建议的工程布局（对齐最终形态，避免 V3 推倒重来）

```
apiarist/
├─ Cargo.toml                 # workspace
├─ crates/
│  ├─ apiarist-core/              # 内核：会话 / 模型管理 / 上下文 / 端点 / 状态库
│  └─ apiarist-cli/               # V0 客户端；V3 后保留为调试入口
└─ docs/                      # 规格与决策
```

- V0 **不建** `apiarist-view`（GPUI）工程，等 V3 再起，避免空壳 crate；
- `apiarist-core` 的模块边界按 [blueprint.md](blueprint.md) §2 的功能编号预留：V0 先落 `K`（部分）、`M`（模型侧）、`X`（端点）、`S/会话`。

### 3.4 端点清单（V0）

**ACP 兼容子集**（方法名沿用 ACP，后续接真 ACP 客户端不返工）：

| 方法 | 说明 | V0 行为 |
|---|---|---|
| `initialize` | 能力协商 | 回报协议版本与能力；**不要求客户端凭据**（V0 凭据在通道层） |
| `session/new` | 新建会话 | 分配 ID、绑定默认模型、写库 |
| `session/prompt` | 发送一轮 | 组装上下文 → 调模型 → 流式回传 → 落库 |
| `session/list` | 列出会话 | 按更新时间倒序，含名称与最后一条摘要 |
| `session/close` | 结束会话 | 标记结束；**不删除任何东西**（V0 无资产） |
| `set_config_option` | 切换模型 | 会话级切换，校验模型存在 |
| `session/load` | 载入历史 | 返回历史消息（供 CLI 展示与续聊） |

**apiarist 自定义方法**（模型管理属于 apiarist 自己的面）：

| 方法 | 说明 |
|---|---|
| `_apiarist/model/list` | 列出已配置端点与可用模型 |
| `_apiarist/model/add` | 新增端点：`name` / `base_url` / `api_key` / `model` |
| `_apiarist/model/use` | 切换当前会话模型（与 `set_config_option` 二选一，后者为 ACP 兼容入口） |
| `_apiarist/model/default` | 设置默认端点与默认模型 |
| `_apiarist/model/check` | 连通性校验：最小请求探测 + 列出模型清单 |
| `_apiarist/session/rename` | 会话重命名 |

### 3.5 状态库（V0 只 4 张表）

> 存储选型：**SQLite**（沿用上游已验证经验，见 [goose 源码导读](research/goose-source/01-module-annotations.md) §5.1；WAL、每条消息一事务、版本号迁移）。**这是建议，需确认**（见第 9 节）。

| 表 | 列（V0 最小集） | 说明 |
|---|---|---|
| `sessions` | `id` PK、`name`、`provider_ref`、`model`、`created_at`、`updated_at`、`ended_at`、`status` | `provider_ref` 指向 `model_endpoints.id`；`status` ∈ `active` / `ended` |
| `messages` | `id` PK、`session_id` FK、`role`、`content`、`created_at`、`seq` | `role` ∈ `system` / `user` / `assistant`；`content` 存**文本 + 结构化块 JSON**（为 V2 工具预留字段） |
| `model_endpoints` | `id` PK、`name`、`base_url`、`api_key_ref`、`api_kind`、`models_json`、`is_default`、`created_at` | `api_key_ref` **不存明文**，只存凭据库引用；`api_kind` V0 只有 `openai_compatible` |
| `schema_version` | `version` PK、`applied_at` | 迁移版本 |

**V0 明确不建**的表：资产、写意图、审计、usage_ledger、tags、providers_inventory —— 全部推迟到 V1/V2，避免 V0 就背上没跑通的重设计。

### 3.6 模型调用链（OpenAI 兼容）

```mermaid
sequenceDiagram
  participant CLI as apiarist CLI
  participant E as 端点层
  participant S as 会话服务
  participant X as 上下文服务
  participant P as 模型客户端
  participant R as 远端模型服务

  CLI->>E: session/prompt {session_id, text}
  E->>S: 取会话与历史消息
  S->>X: 轮次映射 + 限长
  X->>P: POST /v1/chat/completions (stream=true)
  P-->>X: SSE 增量 chunk
  X-->>E: 增量文本事件
  E-->>CLI: 流式推送
  X->>S: 落库 assistant 消息 + usage
  E-->>CLI: 结束事件（含 usage）
```

**消息映射（V0）**：

| 内部 | OpenAI 兼容请求 |
|---|---|
| 会话级 system 提示 | `messages[0].role = "system"` |
| 用户输入 | `role = "user"` |
| 助手回复 | `role = "assistant"` |
| 工具消息 | **V0 不生成**（字段预留，V2 启用） |

**请求参数**：`model`、`messages`、`stream=true`；`temperature` / `max_tokens` 等**先不暴露**（V0 用服务默认），模型管理里只暴露端点与模型名，避免过早做参数面板。

### 3.7 凭证处理

| 项 | V0 取值 |
|---|---|
| 存储 | Windows **凭据管理器**（DPAPI 保护）优先；不可用时退到仅当前用户可读的文件 |
| 引用 | `model_endpoints.api_key_ref` 只存引用，**日志、列表接口、错误信息一律不返回明文** |
| 校验 | 连通性校验用真实密钥；失败只回**分类后的错误**，不回显服务端原文中的密钥片段 |

---

## 4. 功能需求

优先级：`P0` = V0 必须有；`P1` = V0 想要但可砍。每条给**可测的验收**。

### 4.1 会话（`V0-S`）

| ID | 需求 | 验收 | 优先级 |
|---|---|---|---|
| S-01 | 创建会话，分配 ID、绑定默认模型、落库 | 新建后 `session/list` 立即可见 | P0 |
| S-02 | 列出会话（更新时间倒序，含名称与最后一条摘要） | 3 个会话顺序正确，摘要非空 | P0 |
| S-03 | 查看单会话详情与完整历史 | 历史顺序与发送顺序一致 | P0 |
| S-04 | 会话命名（自动生成 + 可手动改名） | 自动名非空；改名后列表同步 | P0 |
| S-05 | 结束会话（标记 ended，**不删除**） | 结束后仍在列表里，状态为 ended | P0 |
| S-06 | 会话搜索 / 标签 / 分叉 | — | 砍（V2+） |

### 4.2 会话管理 / 上下文（`V0-C`）

| ID | 需求 | 验收 | 优先级 |
|---|---|---|---|
| C-01 | 用户消息落库（先落库再调用模型） | 调用失败时用户消息仍在 | P0 |
| C-02 | 组装上下文：system + 历史轮次 + 本轮输入 | 上下文条数 = 历史轮次 + 1 | P0 |
| C-03 | 流式返回 assistant 增量文本 | CLI 逐字/逐块显示，不等完整响应 | P0 |
| C-04 | assistant 消息落库（含 usage） | 落库后 `session/load` 能读到 | P0 |
| C-05 | 上下文轮数上限（防止无限增长） | 超出上限按策略截断，**V0 策略：保留最近 N 轮 + 首条 system** | P0 |
| C-06 | 上下文超长（服务端 4xx）→ 分类错误回灌用户 | 显示可读原因，不静默失败 | P0 |
| C-07 | 压缩（compaction） | — | 砍（V2） |
| C-08 | 工具调用轮次 | — | 砍（V2） |

### 4.3 模型管理（`V0-M`）

| ID | 需求 | 验收 | 优先级 |
|---|---|---|---|
| M-01 | 新增模型端点（name / base_url / api_key / 默认模型） | 新增后 `_apiarist/model/list` 可见 | P0 |
| M-02 | 凭证存储不落明文 | 库内与日志中搜不到明文 key | P0 |
| M-03 | 列出端点与模型清单 | 清单来自服务端 `/v1/models`，取不到时回退到配置里的默认模型 | P0 |
| M-04 | 连通性校验（最小请求探测） | 成功回 ok；失败回**分类原因**（连接 / 认证 / 限流 / 未知） | P0 |
| M-05 | 会话级切换模型 | 切换后新请求打到新模型；历史不变 | P0 |
| M-06 | 设置默认端点与默认模型 | 新建会话自动用默认 | P0 |
| M-07 | 删除 / 修改端点 | — | P1 |
| M-08 | 多厂商原生协议（Anthropic / Gemini 等） | — | 砍（V4；V0 只 OpenAI 兼容） |
| M-9 | 在线模型目录与能力表 | — | 砍（V4） |

### 4.4 内核基础设施（`V0-I`）

| ID | 需求 | 验收 | 优先级 |
|---|---|---|---|
| I-01 | 单实例（重复启动被拒并指向已有实例） | 第二次启动提示端口与 token 位置 | P0 |
| I-02 | loopback 绑定 + token 握手 | 非本机地址连不上；无 token 握手被拒 | P0 |
| I-03 | 状态库建库、迁移、外键与 WAL | 首次启动建库；版本号写入 | P0 |
| I-04 | 结构化日志（密钥只记占位符） | 日志中无明文 key | P0 |
| I-05 | 优雅退出：关闭连接、落盘、退出 | Ctrl-C 后无残留进程、无半写消息 | P0 |
| I-06 | 崩溃后重启可恢复（未完成轮次不留脏状态） | 强杀后重启，会话可继续 | P0 |
| I-07 | 固定负载下的内存曲线记录（**只记录，不设门槛**） | 产出曲线文件 | P1 |

### 4.5 端点与协议（`V0-X`）

| ID | 需求 | 验收 | 优先级 |
|---|---|---|---|
| X-01 | `initialize` / `session/*` 四件套 | CLI 可完成 S1–S3 | P0 |
| X-02 | `_apiarist/model/*` 五个方法 | 模型管理全部通过 CLI 完成 | P0 |
| X-03 | 方法名与 ACP 兼容子集一致 | 与 ACP 规范方法名逐字对齐 | P0 |
| X-04 | 流式事件协议（增量文本 / 完成 / 错误） | 客户端能区分三种结束态 | P0 |
| X-05 | 断线重连（快照 + 事件游标） | — | P1（V0 先做「重连后重新拉历史」） |

---

## 5. V0 错误分类矩阵

| 场景 | 判定 | V0 行为 |
|---|---|---|
| 连不上端点 | TCP / DNS 失败 | 回「无法连接 + base_url」，模型管理里报配置问题 |
| 认证失败 | 401 / 403 | 回「密钥无效或无权限」，**不回显服务端原文** |
| 限流 | 429 | 回「被限流」，提示稍后重试；**V0 不自动重试** |
| 上游 5xx | 5xx | 回「上游错误 + 状态码」 |
| 超时 | 本地读超时 | 回「响应超时」；**已产生的部分文本不丢弃**，标记该轮未完成 |
| 上下文超长 | 400 且报 context length | 回「上下文超长」，提示需开新会话（V0 无压缩） |
| 模型不存在 | 404 / 400 model not found | 回「模型不存在」，并列出可用模型 |
| 流中途断 | SSE 半途 EOF | 已收增量保留；该轮标记未完成；**不自动重试**（避免重复内容） |
| 内核状态库错误 | SQLite 错误 | 明确报「内核状态错误」，**不静默丢消息** |

> 原则（承接 [security.md](security.md) 第 9 节）：**失败必须可见**，不静默、不吞、不把上游原文直接透给用户。

---

## 6. V0 实施顺序（建议）

| 步骤 | 内容 | 产出 | 依赖 |
|---|---|---|---|
| 0 | workspace + `apiarist-core`/`apiarist-cli` 骨架 + 单实例 + WS 通道 + 握手 | `apiarist serve` / `apiarist connect` 能握手 | — |
| 1 | 状态库 4 表 + 迁移 + 会话服务（S-01…S-05） | CLI 能建/列/看会话 | 步骤 0 |
| 2 | 模型管理（M-01…M-06）+ 凭证存储 | 能配端点、能校验连通 | 步骤 1 |
| 3 | 上下文与调用（C-01…C-06）+ SSE 流式 | **S1/S2/S3 三个场景全通** | 步骤 2 |
| 4 | 错误矩阵 + 优雅退出 + 崩溃恢复 + 证据包 | V0 验收证据落盘 | 步骤 3 |

**V0 完成的定义**：三个场景全通 + 错误矩阵逐条可复现 + 证据包落盘。功能清单里 P1 项可砍，P0 项不可砍。

---

## 7. V0 验收与证据

沿用既有证据纪律（[evidence.md](research/evidence.md)）：**文档一致 ≠ 能力证明**。V0 产出物：

| 产物 | 内容 |
|---|---|
| `docs/research/probes/<date>-v0/INDEX.md` | 索引与状态 |
| `artifacts/*.log` | 三个场景的**实际命令与原始输出**（不截断、不美化） |
| `artifacts/*.json` | 状态库关键表的实读快照（会话数、消息数、列内容） |
| `artifacts/memory-*.csv` | 固定负载下的进程内存采样（**只记录，不设通过线**） |

判定口径：截图/文本判读为 `C` 级，原始输出与库读数为 `FACT/A`。

---

## 8. V0 不改变的裁定 / 被暂缓的裁定

| 裁定 | V0 状态 |
|---|---|
| U8 原生 GUI、不做浏览器 | **不变**；V0 的 CLI 是临时开发入口 |
| U7 不 fork goose | **不变**；V0 自研，`reference/goose` 仅作协议与工程参照 |
| U4 仅远端模型 | **不变**；V0 只接远端 OpenAI 兼容端点 |
| U10/U11/U12 写面收敛与资产治理 | **暂缓到 V1**；V0 不写任何文件，故无冲突面 |
| U9 OS 级沙箱 | **暂缓到 V4**；V0 无工具执行进程，暂无强制力对象 |
| U14 GPUI + GPUI Kit | **不变**；V0 不建视图工程 |
| ACP 单通道 | **不变**；V0 端点命名即按 ACP 兼容子集设计 |

> 暂缓不是撤销。V1 起，写面收敛与资产生命周期**必须**先于任何写文件能力上线（否则会出现「先能写、后补治理」的倒序风险）。

---

## 9. V0 的 `UNKNOWN` 与待确认

| # | 待确认 | 我的建议 | 影响 | 当前状态 |
|---|---|---|---|---|
| 1 | 「按 openapi 的方式接」= **OpenAI 兼容的 chat completions**（`/v1/chat/completions` + SSE），而非各家原生协议 | 按此理解 | 若理解有偏，模型客户端层要重做（其余不变） | **已按此实现**（`provider.rs`），待追认 |
| 2 | 状态库选型 | SQLite（上游已验证） | 换库要改状态层接口 | **已被实现覆盖**：SQLite + rusqlite + WAL，`state.rs` |
| 3 | 客户端形态 | CLI 临时入口，协议与 V3 视图一致 | 若 V0 就上原生视图，依赖 ADR 0005 的 G1–G6 闭环 | **已被实现覆盖**：CLI（`crates/apiarist-cli`），协议为 JSON-RPC over WS |
| 4 | 凭证存储 | 凭据管理器优先，文件兜底 | 影响是否需要额外的 Windows API 依赖 | **已被实现覆盖**：`keyring` 3（Windows 凭据管理器），`api_key_ref` 只存引用 |
| 5 | 端点路径与端口分配 | 随机端口 + 本地 token 文件 | 影响多实例与热重启体验 | **已按建议实现**（`127.0.0.1:0` 随机端口 + `endpoint.json`），待追认 |
| 6 | 上下文轮数上限 N | 先取一个保守常数并**可配置**，实测后再定 | 影响 token 成本与可用性 | **已按建议实现**：默认 40 条（`max_context_messages`），**上限未实测触发** |

---

## 10. 实现状态与实测结果

日期：2026-11-09 · 状态：V0 **已实现并实机跑通**（代码在本仓库 `crates/`）· 证据包：[probes/2026-11-09-v0/](research/probes/2026-11-09-v0/INDEX.md)

本节把第 4 节的 30 条功能需求按实测结果回填。判定口径：`FACT/A` = 本机一手运行输出或库读数。

> **后续修订注记（2026-11-10）**：本节是 **V0 当日的实现状态快照**，不是当前能力清单。此后已按 [ADR 0006](decisions/0006-agent-tools-and-permission.md) 落地会话工作目录绑定、六个模型工具、PowerShell 执行、分级授权记忆与 CLI / GUI 确认（[实机证据](research/probes/2026-11-10-agent-tools/RESULT.md)，29/29 断言通过）。**同时登记纪律偏离**：本文开头「治理先于写文件能力」的要求只完成了写面收敛与授权确认（进程内约定级），资产治理与 OS 级沙箱仍未实现。下文 10.3 的 V1–V10 限制项各自是否闭环，须以对应证据包为准，不得由本节推断。

### 10.1 需求回填表

**会话（`V0-S`）**

| ID | 需求 | 实测结果 | 状态 |
|---|---|---|---|
| S-01 | 创建会话并落库 | `session/new` 返回 UUID，`session/list` 立即可见 | ✅ 已实测 |
| S-02 | 列出会话（倒序 + 摘要） | 列表含 ID/状态/消息数/模型/名称 | ✅ 已实测 |
| S-03 | 查看单会话详情与历史 | `session/load` 返回 6 条消息，顺序与发送一致 | ✅ 已实测 |
| S-04 | 会话命名（自动 + 手改） | 自动名取首条用户消息前 24 字；改名生效 | ✅ 已实测 |
| S-05 | 结束会话（标记，不删） | `close_session` 只改 `status`，数据仍在 | ✅ 已实现（未触发） |
| S-06 | 搜索 / 标签 / 分叉 | — | ⛔ 砍（V2+） |

**会话管理 / 上下文（`V0-C`）**

| ID | 需求 | 实测结果 | 状态 |
|---|---|---|---|
| C-01 | 用户消息先落库再调模型 | 库读数确认 user 消息先于 assistant 落库 | ✅ 已实测 |
| C-02 | 组装 system + 历史 + 本轮 | S2/S3 的模型正确复述上一轮 → 历史进入上下文 | ✅ 已实测 |
| C-03 | 流式返回增量文本 | CLI 逐块显示，未等完整响应 | ✅ 已实测 |
| C-04 | assistant 消息落库（含 usage） | 3 条 assistant 均带 `usage_json`（token 计数） | ✅ 已实测 |
| C-05 | 上下文轮数上限 | 上限 40 条逻辑已实现 | ⚠️ 已实现未触发（U2） |
| C-06 | 上下文超长分类回灌 | 错误分类矩阵在 `provider.rs` 中实现 | ⚠️ 已实现未实测 |
| C-07 / C-08 | 压缩 / 工具轮次 | — | ⛔ 砍（V2） |

**模型管理（`V0-M`）**

| ID | 需求 | 实测结果 | 状态 |
|---|---|---|---|
| M-01 | 新增端点 | `model add` 落库并可列出 | ✅ 已实测 |
| M-02 | 凭证不落明文 | 全库扫描 `plaintext_secret_hits: []` | ✅ 已实测 |
| M-03 | 列出端点与模型清单 | 清单来自服务端 `/v1/models`，失败回退配置默认 | ✅ 已实测 |
| M-04 | 连通性校验 | `model check` 返回连通 + 模型清单 | ✅ 已实测 |
| M-05 | 会话级切换模型 | 切换后新请求打到新端点，历史不变 | ✅ 已实测（链路，差异见 U4） |
| M-06 | 设置默认端点与模型 | 新建会话自动用默认 | ✅ 已实现（未触发断言） |
| M-07 / M-08 / M-09 | 删改端点 / 原生协议 / 在线目录 | — | ⛔ 砍 / P1 / V4 |

**内核基础设施（`V0-I`）**

| ID | 需求 | 实测结果 | 状态 |
|---|---|---|---|
| I-01 | 单实例 | 重复启动被拒，回报端口 + pid | ✅ 已实测 |
| I-02 | loopback + token 握手 | `127.0.0.1` 绑定，首帧 `initialize` 校验 token | ✅ 已实现（非本机地址/无 token 拒绝未单独实测） |
| I-03 | 状态库建库 / 迁移 / 外键 / WAL | 4 表 + `schema_version=1`，WAL + 外键 + busy_timeout | ✅ 已实测 |
| I-04 | 结构化日志，密钥只记占位符 | 日志无明文 key | ✅ 已实现 |
| I-05 | 优雅退出 | **V0 当日**：源码已接线（`ctrl_c()` + axum `with_graceful_shutdown` + 退出前删 `endpoint.json`）；自动化触发 Ctrl-C 失败，但纯 Python 基准同样失败 → 夹具失效，结论 UNKNOWN（U3）。**2026-11-10 更新**：新增 `kernel/shutdown` RPC，视图关窗时触发优雅停机，实测 `endpoint.json` 删除 / 端口关闭 / 进程退出（[证据](research/probes/2026-11-10-view-kernel-lifecycle/RESULT.md)）；**Ctrl-C 路径本身仍未实测** | ✅ 端点路径已实测（Ctrl-C 仍 UNKNOWN） |
| I-06 | 崩溃后可恢复 | 强杀后重启，会话可继续（`endpoint.json` 残留靠端口探测覆盖） | ✅ 已实测（L2 残留） |
| I-07 | 内存曲线 | — | ⛔ 未做（U1，P1） |

**端点与协议（`V0-X`）**

| ID | 需求 | 实测结果 | 状态 |
|---|---|---|---|
| X-01 | `initialize` / `session/*` | CLI 完成 S1–S3 | ✅ 已实测 |
| X-02 | `_apiarist/model/*` | 模型管理全部走 CLI | ✅ 已实测 |
| X-03 | 方法名与 ACP 兼容子集一致 | `initialize` / `session/{new,prompt,list,close,load}` / `set_config_option` | ✅ 已实现 |
| X-04 | 流式事件协议（三态区分） | 增量 / `end_turn` 完成 / 错误三态可区分 | ✅ 已实测 |
| X-05 | 断线重连（快照 + 游标） | — | ⛔ V0 只做「重连后重新拉历史」 |

### 10.2 汇总

| 分类 | 条数 |
|---|---|
| ✅ 已实测通过 | 21 |
| ⚠️ 已实现未触发 / 未验证 | 6 |
| ⛔ 明确砍掉（V0 out of scope） | 9 |

**V0 三个验收场景（S1 / S2 / S3）全部在真实模型上跑通**，端点为本地 OpenAI 兼容服务 `http://localhost:8000/v1`（模型 `radiance`）。按第 6 节「V0 完成的定义」：三个场景全通 ✅ + 错误矩阵**部分**可复现（4/9 类）+ 证据包落盘 ✅。

### 10.3 已知限制（详见证据包 §6）

1. 服务端 `reasoning_content` 被**合并进正文**落库与显示 → V1 需拆字段，否则未来做「思考折叠」时数据已污染。
2. 强杀内核后 `endpoint.json` 残留 → V1 补优雅退出清理 + 启动自愈。
3. 状态库只有 `schema_version` 常量、无迁移框架 → V1 引入版本化迁移。
4. **Windows 上没有 SIGTERM 等价路径**，优雅退出只依赖 Ctrl-C（`server.rs:89-108` 的 `terminate` 在非 Unix 分支是 `pending()`）→ 托盘退出、服务管理器停止等场景需要一条**跨平台停机端点**（WS 控制消息或 `POST /shutdown`），这是 V1 的必备项，不是可选项。
5. 自动化投递 Ctrl-C 事件未能终止内核，但**纯 Python 基准进程在同样方式下也未被终止** → 属测试夹具失效，**不构成 apiarist 缺陷的证据**（见证据包 `graceful-exit-ctrlc-probe.md`）。

**2026-11-10 复核（不改写 V0 当日结论，[ADR 0007](decisions/0007-view-kernel-lifecycle.md)）**：

- 限制 2：正常关窗已由 `kernel/shutdown` 删除 `endpoint.json`；残留覆盖（启动自愈）在 [生命周期证据 E 场景](research/probes/2026-11-10-view-kernel-lifecycle/RESULT.md) 实测。**强杀仍会残留**——OS 直接终止进程，收尾代码没有执行机会。
- 限制 4：停机端点已落地，形态是 WS 方法 `kernel/shutdown`（非 `POST /shutdown`）；Windows 上不再只有 Ctrl-C 一条优雅退出路径。
- 限制 5：Ctrl-C 夹具结论**不变，仍为 UNKNOWN**。新端点是另一条已实测的路径，不能倒推「Ctrl-C 已验证」。

### 10.4 实际工程布局（与 §3.3 建议一致）

```
apiarist/
├─ Cargo.toml                 # workspace
├─ crates/
│  ├─ apiarist-core/              # 内核：state / models / provider / context / endpoint / server / paths
│  └─ apiarist-cli/               # CLI 客户端：serve / session / chat / model
├─ scripts/run-v0-scenarios.sh # 三场景可复现脚本
└─ docs/
```

### 10.5 怎么用（当前可运行）

```bash
cargo build
./target/debug/apiarist.exe serve                      # 常驻内核（前台）
./target/debug/apiarist.exe model add lan "本地 llama.cpp" http://localhost:8000/v1 --model radiance
./target/debug/apiarist.exe model check
./target/debug/apiarist.exe chat "用一句话说明 Rust 的所有权规则"
./target/debug/apiarist.exe session list
```

数据目录默认 `%LOCALAPPDATA%\apiarist`，可用 `APIARIST_DATA_DIR` 覆盖（测试时用 `tmp/apiarist-v0-data`）。

---

## 11. 关联

[blueprint.md](blueprint.md) · [architecture.md](architecture.md) · [product.md](product.md) · [security.md](security.md) · [evidence.md](research/evidence.md) · [ADR 0003](decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](decisions/0004-session-workspace-and-asset-governance.md) · [ADR 0005](decisions/0005-ui-framework-gpui-kit.md) · [goose 源码导读](research/goose-source/INDEX.md) · [goose 能力全景](research/goose-capability-analysis.md) · [V0 实机证据包](research/probes/2026-11-09-v0/INDEX.md)
