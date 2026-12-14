# ADR 0006 · Agent 工具、会话工作目录绑定与授权分级记忆

日期：2026-11-10 · 状态：**已裁定（`USER`）** + **已实现（`FACT` / 本机实机 C 级证据）** + 部分 `OPEN` · 影响：L1 内核工具循环、状态库、CLI 与原生视图
关联：[ADR 0004](0004-session-workspace-and-asset-governance.md) D1 / D2 / D4 · [security.md](../security.md) · [architecture.md](../architecture.md)

## 背景

V0 的模型只能做对话处理：没有文件读写、没有脚本执行、没有环境变量读取，会话也没有绑定工作目录。用户于 2026-11-10 提出三项能力要求，并对实现形态作了四项裁定。**本 ADR 只覆盖「让模型能干活」的授权与工具层；ADR 0004 的资产治理（冷归档、写意图仲裁、软删除、审计、成果保护）不在本轮范围，仍是 `OPEN`。**

## 决策（`USER`，2026-11-10）

| # | 裁定 | 效力 |
|---|---|---|
| U1 | 每个会话绑定**独立工作目录**，采用**自动分配 + 可改绑** | 新建会话自动分配 `data_dir/workspaces/<session_id>`；可显式改为已存在的绝对目录 |
| U2 | 授予模型**工作目录内读写权限且免确认**；访问其他目录须用户授权确认；**写其他会话目录按 ADR 0004 D2 一律硬拒绝** | 硬拒绝先于授权，不进确认流程、不允许用户批准绕过 |
| U3 | 模型可执行脚本、读取环境变量、使用工具权限；执行脚本用 **PowerShell**（脚本在工作目录内运行但能触达沙箱外，因此**执行本身也要过授权**） | 明确承认脚本执行是授权面，不是文件门控的附庸 |
| U4 | 授权确认的记忆粒度采用**分级记忆**：目录外访问按**具体路径前缀**记忆（批准 `D:\x` 后其子树免问）；脚本执行、环境变量读取按**类别**记忆（本会话批准一次后同类免问） | 记忆只在**本会话**内有效；「允许一次」不写入记忆 |

> 裁定原文中的三项 Recommended（自动分配 + 可改绑 / PowerShell / 分级记忆）均按上表落地；「工作目录内读写免确认」与「写其他会话目录硬拒绝」为既定边界，未作放宽。

## 1. 已落地实现（`DESIGN` + 本机实机证据）

| 位置 | 内容 |
|---|---|
| `apiarist-core/src/state.rs` | `schema_version = 3`：`sessions.working_dir`、`messages.tool_json`；改绑写入 `set_session_working_dir` |
| `apiarist-core/src/endpoint.rs` | `session/new` 自动分配目录、`_apiarist/session/workspace` 改绑、`/workspace` 内置命令、`build_sandbox` 汇总所有会话目录；`run_prompt` 工具循环（最多 8 回合） |
| `apiarist-core/src/tools/`（mod/auth/fs/exec/env/mcp） | 六个工具定义与执行：`read_file` / `write_file` / `list_dir` / `run_script` / `get_env` / `list_env`；路径解析、门控与审计接入 |
| `apiarist-core/src/permission.rs` | `Broker`：`permission/request` 通知 + `permission/reply` 请求 + `permission/resolved`；分级记忆与盘符根保护 |
| `apiarist-core/src/context.rs` | 把 `assistant.toolCalls` 与 `tool` 结果按**不可分割块**装配回 OpenAI 兼容上下文，裁剪不切断配对 |
| `apiarist-core/src/client.rs` | `Client::call_with`：等待 prompt 结果期间可回发 `permission/reply`（CLI 终端确认） |
| `apiarist-cli` | `session new --dir`、`session workspace <id> [dir]`、列表/详情显示工作目录、终端授权提示（1/2/3 选择，默认拒绝） |
| `apiarist-view` | 顶栏显示工作目录、工具进度卡片、**授权确认面板**（允许一次 / 本会话允许 / 拒绝）、不可信文本净化 |

**门控顺序（平台侧强制，ADR 0004 D4）**：工作目录内 → 直接放行；写操作命中其他会话目录 → 硬拒绝；其余目录外访问 → 查会话记忆 → 未命中则推授权请求（300s 超时按拒绝、轮次取消按取消）；`run_script` / `get_env` 按类别走同一流程；`list_env` 只给变量名、免授权。

**工具循环**：模型流式 `tool_calls` 按 index 累积 → 落库 assistant 行（`tool_json.toolCalls`）→ 逐个执行 → 落库 tool 行（`tool_json.toolCallId`）→ 重新装配上下文请求模型 → 直到无工具调用或达到 8 回合。中断 / 取消时给所有已发出的调用补 tool 结果，保证上下文不出现悬空 `tool_call_id`。单次工具输出上限 24000 字；脚本默认超时 120s、上限 600s。

**证据**：`scripts/verify-agent-tools.mjs` 以 mock OpenAI 兼容服务 + 独立数据目录的真实内核跑完整链路，结果见 [实机证据 RESULT.md](../research/probes/2026-11-10-agent-tools/RESULT.md)。覆盖：目录内免确认落盘、目录外授权与路径前缀记忆、脚本与环境变量授权及拒绝、跨会话硬拒绝、工具消息落库与上下文回灌、自动分配 / 改绑及其边界、`/workspace`、CLI 终端授权。

## 2. 边界与残余风险（如实声明）

- **不是 OS 级沙箱**。当前是**进程内约定级**门控（路径规范化 + canonicalize + Broker），OS 级隔离机制与默认档位仍是 `OPEN`（ADR 0004 第 5 节 / [security.md](../security.md) 第 8 节），不得宣称隔离已生效。
- **`run_script` 获批后可绕过文件门控**：PowerShell 能读写工作目录之外的任意路径、读取环境变量、发起网络连接。这正是 U3 要求「执行本身过授权」的原因，但按 U4 选择「本会话允许」后，本会话内后续脚本不再逐条确认。**这是已知且被接受的残余风险**，缓解只能靠 OS 级沙箱（未落地）或改变 U4 粒度。
- **授权记忆不持久化**：`Broker` 的 grants 在内存中，内核重启即失效；不跨会话、不跨进程。
- **盘符根 / UNC 根不记忆**：批准「列 `D:\`」只按本次放行，避免一次确认放开整盘。
- **改绑有硬边界**：目标须为已存在的绝对目录，不得与其他会话目录（含历史自动分配目录）互相包含，不得绑定内核数据目录或其上级——否则「目录内免确认」会顺带放开状态库、握手 token 与整个会话私有区。
- **资产治理仍未实现**：`scratch` / `artifact`、冷归档、写意图表、软删除回收区、结构化审计、配额与改动汇总均属 ADR 0004 D3，**本轮未做**。会话结束不删产物，磁盘上会持续积累会话目录。

## 3. 仍未裁定 / 后续

1. OS 级沙箱机制与默认档位（沿用 ADR 0004 / security.md 的 `OPEN`）；在它落地前，脚本执行的授权只约束「是否问过用户」，不约束「进程能做什么」。
2. ADR 0004 第 3 节的共享路径写意图仲裁（lease 锁 / 乐观写集）：当前仅按路径前缀授权，**无并发写冲突仲裁**。
   > **2026-11-29 更新**：共享路径的文件级 `write_intents` 仲裁已落地（其他会话持有时拒绝并审计）；长任务显式 lease 升级与冲突排队仍为 `TARGET`。
3. 资产治理全套（P1 / P3）、配额与保留期、软删除与回滚、审计事件的存储格式。
4. 授权记忆是否持久化、是否支持「按会话撤销 / 查看已授权范围」。
5. GUI 授权面板的正式人工用例与像素级取证（本次只做了协议与内核自动化验证，GUI 代码已编译通过）。
6. 工具集扩展（HTTP 检索、diff、批量操作）及其授权档位。
   > **2026-12-09 更新**：`edit_file` 与 grep/glob 检索工具已完成设计对照并裁定，见 §5 增补节；HTTP 检索（`web_fetch` / `web_search`）已在后续波次落地；diff 与批量操作仍为 `OPEN`。
7. **真实模型服务的 function calling 兼容性未实测**：本轮验证由 mock OpenAI 兼容服务返回预设 `tool_calls`；内网 llama.cpp / 实际部署的服务端是否接受 `tools` + `tool_choice`、是否按 `index` 分片回传调用、是否给 `tool_call_id`，均需单独实机验证。29 条断言证明的是**内核链路与治理行为**，不是「已在真实模型上跑通」。

## 4. 关联

[README](../../README.md) · [architecture.md](../architecture.md) · [security.md](../security.md) · [ADR 0004](0004-session-workspace-and-asset-governance.md) · [实机证据](../research/probes/2026-11-10-agent-tools/RESULT.md) · [edit_file 工具面设计对照](../design/edit-file-tool-surface-design.md)

## 5. 增补：edit_file / 检索工具面裁定（`USER`，2026-12-09）

背景：mcode 开源 harness 调研（[mcode 调研](../research/minimax-mcode-harness-analysis.md) §3.15–3.17）与设计对照（[设计文档](../design/edit-file-tool-surface-design.md)）确认工具面存在结构性缺口——无专用编辑工具（模型只能 `write_file` 整覆，token 成本高且易丢内容）、无专用检索工具（检索靠 `run_script` 走 shell，绕开过滤/分页/敏感文件排除）。本节裁定其六项开放问题；实现契约、匹配梯、护栏与测试计划见设计文档 §5–§6，**本节只记裁定与效力，实施细节不在本 ADR 展开**。

| # | 裁定 | 效力与边界 |
|---|---|---|
| A1 | `edit_file` 采用**唯一字符串替换契约**：`path` + `edits[]`（`old_string` / `new_string`）+ `replace_all`；批量 edits 全部对原始内容匹配、逆序应用；**不引入行号寻址** | 与 U2 授权边界一致：目录内免确认、目录外走门控、跨会话硬拒绝；不新增 RPC 方法名与 JSON 字段 |
| A2 | 匹配梯取**两级**：精确匹配优先 → 受控模糊（归一化比较 + 映射回原文 span），配**保真守卫**与**膨胀守卫**，均 fail-closed；**不做 regex 梯** | 模糊回退路径留配置开关（小模型场景收益不明时可关）；守卫阈值入具名常量可测 |
| A3 | 先读后写取**弱校验**：会话级 read-set 指纹（内存态、不落库），磁盘失配不拒绝、回灌最新内容摘要 | read-set 是投影辅助不是权威状态，与「内核唯一权威」不冲突；不改变 ADR 0013 D3 覆盖快照链路 |
| A4 | grep / glob 为**内核独立工具**（路线 A）：引入 regex / globset / ignore 三个纯 Rust 依赖（无 FFI、无平台面，交付说明按仓规登记）；敏感文件排除（.env、私钥、ssh 配置）**内核强制**，`include_ignored` 也绕不开 | 检索为只读语义：目录内免授权、目录外走 U2 门控读档；工具描述明令禁止经 `run_script` 调 grep/rg 绕过过滤 |
| A5 | 波次 1 **维持串行执行**，仅在工具定义登记只读性元数据；并行化待 `qwen3_strata` 档的并行结果归属问题（[ADR 0008](0008-tool-call-profile-strata.md) §1）核对后单独立项 | 不改动本 ADR §1 的工具循环；`generic` 档端点可先行并行 |
| A6 | 批量 edits **整次原子**（任一失败零落盘）；`read_file` 输出加 `N→` 行号前缀为配套前置，属行为变更，落地时先跑全量 UI 场景盘点并同步历史重放断言 | 失败文案遵循「可行动文案」原则（每种失败给下一步动作）；行号前缀只进工具结果文本，不进存储/审计字段 |

裁定依据：设计文档 §2 三方对照（mcode 源码取证 × apiarist 代码事实 × [文件工具调研](../research/agent-file-tool-context-injection.md) 结论 1–4）。未核实项（mcode 膨胀守卫阈值的 opencode 原始出处、read 2000 行上限与 apiarist `DEFAULT_READ_LINES` 数值巧合）登记于设计文档 §8 表尾，**不得凭印象实现**。
