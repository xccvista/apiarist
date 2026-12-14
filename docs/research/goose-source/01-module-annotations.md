# 01 · goose 源码注释地图（逐模块 / 逐文件）

日期：2026-11-09 · 状态：分析文档（`FACT/A`，源码可回读） · 路径基准：`reference/goose/`
关联：[INDEX.md](INDEX.md) · [02-business-flows.md](02-business-flows.md) · [03-core-and-drop.md](03-core-and-drop.md)

---

## 1. 怎么读这份地图

- 每个条目给：**一句话职责** + **关键符号与行号** + **对 apiarist 的意义**（意义一栏是分析判断，不改变任何裁定）。
- 「关键符号」只列真正决定行为的入口；工具函数、测试、re-export 不列。
- 「意义」三档含义：`继承` = 思路与结构值得借鉴；`重写` = 机制可借鉴但实现要自研；`跳过` = 与 apiarist 边界无关。

## 2. `crates/goose/src` 总览

`crates/goose/src/lib.rs:6-59` 导出 50+ 个 `pub mod`，是全内核的公共面。按体量与角色分五组：

| 组 | 模块 | 规模（行） | 一句话职责 | 对 apiarist |
|---|---|---|---|---|
| **执行内核** | `agents/` | 52,331 | 状态机算子、扩展管理、工具执行、子代理 | 继承 |
| | `hooks/` | 2,224 | 12 类生命周期事件钩子 | 继承 |
| | `permission/` | 823 | 权限判定、检查器、只读判定 | 继承 |
| | `security/` | 3,301 | 恶意扫描 / 出网检查 / 对抗审查 | 重写 |
| | `tool_inspection.rs` `tool_monitor.rs` `tool_call_labels.rs` `action_required_manager.rs` `elicitation.rs` | — | 工具检查、重复调用监控、标签、待确认管理 | 继承 |
| **协议面** | `acp/` | 24,021 | ACP server / client-provider / transport / 自定义方法 | 继承 |
| **状态与配置** | `session/` | 10,869 | SQLite 会话库、导出导入 | 继承 |
| | `config/` | 7,439 | 分层配置、权限文件、声明式 provider | 继承 |
| | `context_mgmt/` | 1,264 | 压缩触发与落库 | 继承 |
| | `token_counter.rs` `context_limit.rs` `session_context.rs` | — | token 计数、上下文上限、会话上下文 | 继承 |
| **模型面** | `providers/` | 35,418 | provider 抽象、注册、格式适配、清单 | 继承（抽象层）/ 跳过（广度） |
| | `model_config.rs` `model_catalog.rs` | — | 模型配置与在线目录 | 继承 / 跳过（在线部分） |
| **生态与自动化** | `recipe/` `scheduler/` `skills/` `plugins/` `hints/` `slash_commands/` `prompts/` `goose_apps/` | 18,461 | 模板、cron、技能、插件、提示文件、斜杠命令、MCP App | 跳过 |
| | `sources.rs` | 2,164 | 文件型 source 的 CRUD 与上下文注入 | 重写（仅注入部分） |
| **外围服务** | `gateway/` `live_voice/` `dictation/` `oauth/` `otel/` `tracing/` `posthog.rs` `checks/` | 17,357 | Telegram 网关、语音、听写、OAuth、遥测 | 跳过 |

## 3. 执行内核：`agents/` 与 `goose-agent`

### 3.1 `crates/goose-agent/`（协议层，独立 crate，24 个 `.rs`）

这是**真正的状态机定义处**，也是 apiarist 自研内核最应先读的一层。

| 符号 | 位置 | 注释 |
|---|---|---|
| `Step`（Operation / Inference） | `crates/goose-agent/src/machine.rs:46-49` | 管线步骤类型：要么执行一个算子，要么做一次模型推理 |
| `StateMachine { steps, cancel, interrupted_step }` | `machine.rs:60-64` | 状态机本体：步骤序列 + 取消令牌 + 被中断步骤索引 |
| `StateMachine::step` | `machine.rs:154-212` | **每轮一次**：按顺序遍历 steps，逐步检查取消，首个 `Applied` 立即返回，全部 `NotApplicable` 则 `Yielded` |
| `StateMachine::run` | `machine.rs:233-248` | **主循环**：`loop { load → step → apply }`，遇 `Yielded` / `Cancelled` 退出 |
| `StateMachine::apply` | `machine.rs:214-231` | 把算子产生的 effect 落到会话状态（**先持久化后 emit**） |
| `StateMachine::finalize` | `machine.rs:250-285` | 收尾：给未完成工具调用补 `interrupted` 错误响应，逐 step 调 `finalize_cancellation` |
| `Operation` / `Inference` / `RunStatus` / `StepResult` | `crates/goose-agent/src/operation.rs:91-149 / 160-176 / 179-183 / 185-189` | 算子接口与状态枚举 |
| `ends_turn()` | `operation.rs:76-87` | 轮次终止判定：末条为 assistant 且不含 ToolRequest / ActionRequired |
| `InferenceRunner::infer` | `crates/goose-agent/src/inference.rs:450-627` | 推理步骤：`should_infer` → `messages_for_provider` → `provider.stream` → 回灌 chunk → 空响应重试 |
| `MAX_EMPTY_RESPONSE_RETRIES = 3` | `inference.rs:78` | 空响应重试上限 |
| `ToolApprovalOperation` | `crates/goose-agent/src/tool_approval.rs:161-193` | 审批步骤：扫 `tool_calls` 的 `Unchecked` / `UserAnswered` 状态 |
| `stop_hook` 默认阻塞上限 | `crates/goose-agent/src/stop_hook.rs:25` | `DEFAULT_DENY_LIMIT = 8` |

### 3.2 `crates/goose/src/agents/services.rs`（110 KB，内核门面）

| 符号 | 位置 | 注释 |
|---|---|---|
| `TurnSettings` | `services.rs:115-127` | 单轮参数：`max_turns`、`retry_timeout`、`stop_hook_block_cap`、压缩阈值/token 上限、`tool_call_cutoff`、`auto_effort` |
| `StateMachineServicesConfig` | `services.rs:253-268` | 依赖注入配置：会话管理、权限、provider、调度器、`elicitation_handler`、hooks、`turn_settings` |
| `StateMachineServices::with_config` | `services.rs:346-382` | 构造：建 `ExtensionManager`（`:351`）、`ToolInspectionManager`（`:357`）、`HookManager::load`（`:369`）、跑定时任务（`:378`） |
| **`reply`** | `services.rs:813-837` | **全仓唯一对外回复入口**：注入取消令牌 → `start_reply` → 返回事件流 |
| `start_reply` | `services.rs:839-942` | 取轮次互斥锁（`:896`）→ **持久化用户 prompt**（`:916-918`）→ 异步会话命名（`:920-939`）→ `turn` |
| `turn` | `services.rs:1019-1067` | **确认重入循环**：跑机器 → 若产生工具确认请求则等待应答后重跑（`:1054-1059`），否则结束 |
| `run_machine` | `services.rs:1069-1153` | 装机器：恢复 provider 会话（`:1087`）、取上下文上限（`:1104`）、`create_state_machine`（`:1109`）、`Emitter::new`（`:1123`）、`run_goose`（`:1127`）、`tokio::select!` 事件优先（`:1136`） |
| `create_state_machine_with_lease` | `services.rs:750-796` | 按 `TurnSettings` 组装步骤序列、注入取消令牌 |
| `submit_tool_confirmation` | `services.rs:634-703` | 客户端回传审批决定的入口：`Permission::Cancel` 归一为 `DenyOnce`（`:649-653`） |
| `resume_turn` | `services.rs:960-994` | 从持久化的确认请求恢复轮次 |
| `update_goose_mode` | `services.rs:1225-1239` | 模式变更落库 |
| `DEFAULT_MAX_SESSIONS = 100` | `services.rs:309` | 并发会话上限（`GOOSE_MAX_ACTIVE_AGENTS` 可覆盖） |

### 3.3 `crates/goose/src/agents/state_machine/`（算子实现）

模块声明 `agents/state_machine/mod.rs:8-39`，算子清单与 `name()` 实测值：

| 算子 | 位置 | 作用 |
|---|---|---|
| `tool_approval` | `crates/goose-agent/src/tool_approval.rs:157-159` | 工具审批判定（见 §7） |
| `tool_execution` | `agents/state_machine/ops_toolcalling.rs:731-733` | 工具真正执行与结果回灌 |
| `remaining_tool_calls` / `unhandled_tool_calls` | `ops_remaining_tool_calls.rs:49-51` | 未处理工具调用兜底 |
| `pre_tool_hook` | `state_machine/pre_tool_hook.rs:29-54` | PreToolUse 阻塞型钩子 |
| `skills` / `recipe` / `subagent` | `ops_skills.rs:255` / `ops_recipe.rs:159` / `ops_subagent.rs` | 生态算子（apiarist 跳过） |
| `steer` / `bang_shell` | `ops_steer.rs:47` / `ops_bang_shell.rs:36` | 运行中插话、`!` 直通 shell |
| `context_relevance` / `compaction` / `tool_pair_compaction` | `ops_context_relevance.rs:397` / `ops_compaction.rs:101` / `ops_tool_pair_compaction.rs:52` | 上下文治理 |
| `doctor` / `project` / `status` | `ops_doctor.rs:29` / `ops_project.rs:15` / `ops_status.rs:32` | 环境诊断与状态展示 |
| `retry` / `empty_response` / `exit_on_error` | `ops_retry.rs:77` / `ops_empty_response.rs:19` / `ops_exit_on_error.rs:22` | 韧性算子 |
| `stop_hook` | `state_machine/stop_hook.rs:67-72` | Stop 钩子 |
| `max_turns` | `ops_maxturns.rs:53-67` | 轮次上限，超限 `yielded_with(MAX_TURNS_MESSAGE)` |
| `slash_command` / `auto_effort` | `ops_slash_command.rs:46` / `ops_auto_effort.rs:165` | 斜杠命令、思考档位 |
| `llm` | `crates/goose-agent/src/inference.rs:422-424` | 推理步骤 |
| `session.rs` | `agents/state_machine/session.rs:277-386` | `run_turn_start_hooks`（`:277`）、`run_goose`（`:327`）、**`apply_effects`（`:53-177`）** |
| `inference_preparation.rs` | `:25-90` | 组装 `ExtensionLease`、构建系统提示（`:63`）、注入 turn-context（`:76`） |
| `ops_llm.rs` | `:148-206` | goose 侧 provider 包装：`prepare_tools_for_provider` → `stream_response_from_provider` → 工具名恢复与参数 coerce |

### 3.4 `agents/state_machine_builder.rs`（管线组装）

`build_state_machine` `:92-220` 决定步骤顺序：`SlashCommandOperation`（`:211`）→ 其它 operations（`:123-160`）→ `remaining_operations`（`:176`）→ `extra_operations`（`:196`）→ **`Step::Inference(InferenceRunner)`（`:205-216`）**。`StateMachine::new(steps, cancel)` `:219`。

> apiarist 意义：这套「有序、可重入、每步可取消」的管线抽象是 apiarist 内核最值得继承的结构（`继承`）。

### 3.5 扩展与工具路由

| 符号 | 位置 | 注释 |
|---|---|---|
| `ExtensionConfig` | `agents/extension.rs:156-257` | `#[serde(tag="type")]` 四变体：`Stdio`（`:160`）、`Builtin`（`:182`）、`Platform`（`:197`）、`StreamableHttp`（`:210`） |
| `Envs::DISALLOWED_KEYS` | `agents/extension.rs:91` | 31 个禁止注入子进程的环境变量 |
| `ExtensionManager` | `agents/extension_manager/mod.rs:454-463` | 管理 `scopes / enabling / context / default_client / clients` |
| `ExtensionManager::enable` | `mod.rs:1009` | 启动扩展并写入 session 的 `enabled_extensions`（`select()` `:991-1003`） |
| `ExtensionManager::start` | `mod.rs:872-981` | 按传输类型分派：`StreamableHttp`→`streamable_http::connect`（`:900`）、`Builtin/Platform`→`client_factory`（`:932`）或 `builtin::connect`（`:943`）、`Stdio`→`stdio::connect`（`:949`，注入 `AGENT_SESSION_ID` `:957`） |
| `fetch_public_tools` | `mod.rs:341-383` | 工具可见性过滤（`:359`）+ **加前缀 `"{key}__{name}"`**（`:362-364`）+ 写 `goose_extension` 元数据（`:365`） |
| `recover_mangled_tool_name` | `mod.rs:527-` | 修复模型把 `__` 写成 `.` 的畸形工具名（`:539-555`） |
| `ExtensionLease` | `agents/extension_manager/lease.rs` | 工具解析与调用的实际载体；`call`（`:657-667`）→ `resolve_tool`（`:600-655`）→ `call_resolved`（`:684-`） |
| `McpClientTrait` / `McpClient` | `agents/mcp_client.rs:76` / `:498` | MCP 客户端抽象与实现 |
| `ToolExecutionOperation` | `agents/state_machine/ops_toolcalling.rs:823-991` | 工具执行算子：`pending_advertised_tool_requests`（`:830`）、`dispatch_tool_call`（`:296-352`）、`tool_stream` 合并多路（`:937-950`） |

### 3.6 `agents/` 内其它值得知道的

| 符号 | 位置 | 注释 |
|---|---|---|
| `platform_extensions` 13 项内置扩展 | `agents/platform_extensions/mod.rs:33-215` | `analyze`(tree-sitter) / `todo` / `apps` / `chatrecall` / `extensionmanager` / `scheduler` / `summon`(子代理) / `summarize` / `code_execution`(code-mode) / `developer`(写文件+shell) / `tom` / `skills` |
| `developer` 内置工具 | `platform_extensions/developer/{shell,edit,image,tree}.rs` | **写文件与 shell 的默认实现位置**——apiarist 的「写面收敛」必须从这里改起 |
| `tool_schema_normalize.rs` | `:5-` | 折叠 `oneOf/anyOf` const 联合（注释指明为 Moonshot 严格校验兼容） |
| `subagent_handler.rs` | `:223` | 子代理转发与 SessionEnd 钩子 |
| `moim.rs` | `:92-105` | `turn_context_event()`：构造 `agent_only().with_turn_context()` 的 user 消息 |

## 4. 协议面：`acp/`

### 4.1 文件清单（46 个 `.rs`，24,021 行）

| 文件 | 行数级 | 职责 |
|---|---|---|
| `acp/server.rs` | 3,859 | 服务端主体：`AcpConnection`(`:310`)、`serve`(`:2610`)、`run`(`:2663`)、`on_*` 方法族 |
| `acp/provider.rs` | 4,769 | `AcpProvider`（`:274`）：把**外部 ACP agent 当 provider** 用；权限路由 `:819` |
| `acp/server/dispatch.rs` | 511 | `HandleDispatchFrom<Client>` 实现，核心方法路由表；`MatchDispatchFrom::new` `:30`；`.otherwise` `:472-506` |
| `acp/server/custom_dispatch.rs` | 921 | `#[custom_methods]` 注册表（`:4`），**111 个** `#[custom_method]`（`:33`–`:913`） |
| `acp/server/new_session.rs` | 364 | `handle_new_session`（`:40`） |
| `acp/server/load_session.rs` | 768 | `handle_load_session`：重放历史通知（`:49`、`:182`、`:205`）与权限（`:232`） |
| `acp/server/extensions.rs` | 888 | 扩展增删查 |
| `acp/server/providers.rs` | 1,277 | provider 目录/配置/密钥（`on_list_providers` `:488`） |
| `acp/server/manage_sessions.rs` | 264 | 会话管理：`on_update_working_dir` `:4`、`on_archive_session` `:243`、`on_unarchive_session` `:251` |
| `acp/server/tools.rs` | 177 | `on_get_tools` `:9`、`on_call_tool` `:68`、`on_set_tool_permissions` `:162` |
| `acp/server/tool_calls/conversion.rs` | 886 | ToolRequest/Response ↔ ACP 转换（`:13`/`:65`/`:125`/`:135`） |
| `acp/server/tool_calls/chain.rs` | 199 | `ToolChainTracker`（`:78`）与连续工具调用链判定 |
| `acp/server/message_meta.rs` | 380 | 消息 meta 与 chunk 构造（`:88`、`:92`、`:97`） |
| `acp/server/elicitation.rs` | 253 | 表单 elicitation 桥接（`handle_form_elicitation` `:17`） |
| `acp/server/recipe/**` | 1,213 | recipe handler 与 DTO 转换 |
| `acp/server/schedule.rs` | 469 | 调度 handler（`require_scheduler` `:125`） |
| `acp/transport/mod.rs` | 248 | 路由、Origin/CORS 策略（见 §4.3） |
| `acp/transport/auth.rs` | 36 | `token_matches`（`:9`，常数时间比较）、`check_acp_token`（`:15`） |
| `acp/transport/tls.rs` | 179 | 自签证书（CN `goosed localhost` `:21`）、指纹（`:32-55`）、`setup_tls`（`:80`） |
| `acp/common.rs` | 240 | 权限映射：`PermissionDecision`（`:12`）、`map_permission_response`（`:70`） |
| `acp/handoff.rs` | 618 | 「有界交接备忘录」：`memo_token_budget`（`:36`）、`build_handoff_context_memo`（`:54`） |
| `acp/mcp_app_proxy.rs` | 502 | MCP App 的 HTTP 代理与 guest 服务（`routes()` `:376`） |
| `acp/tool_call_notifier.rs` | 39 | `ToolCallNotifier`（`:7`）：`send_initial`→`SessionUpdate::ToolCall`、`send_update`→`ToolCallUpdate` |

### 4.2 自定义方法机制

- 宏：`crates/goose-acp-macros/src/lib.rs`。`#[custom_methods]` 是作用于 `impl` 块的 `proc_macro_attribute`（`:50-51`），扫描并剥离子项上的 `#[custom_method(RequestType)]`（`:56-71`），据函数签名收集路由（`:73-94`），生成 `handle_custom_request`（`:205-215`）与 `custom_method_schemas`（`:217-224`）。支持 0/1/2 参数三种签名（`:76-82`）。
- wire 类型单点：`crates/goose-sdk-types/src/lib.rs:1-7`（声明 `_goose/*` JSON-RPC 方法的唯一真源）。
- 方法族（按命名空间）：`session/*`（extensions、working-dir、system-prompt、steer、live-voice、rename/archive/export/import 等）、`tools/*`、`apps/*`、`config/*`、`preferences/*`、`defaults/*`、`onboarding/import/*`、`providers/*`、`sources/*`、`dictation/*`、`local-inference/*`、`recipes/*`、`schedules/*`；通知 2 个（`_goose/unstable/session/update`、`_goose/unstable/providers/authentication/device-code`）。

> apiarist 意义：**机制可借鉴（`继承`思路），方法清单整体跳过（`跳过`）**——apiarist 的领域端点是自研的（[architecture.md](../../architecture.md) 第 5 节）。

### 4.3 transport（HTTP/WS）事实

- `AcpOriginPolicy { exact_origins, allow_loopback }` `acp/transport/mod.rs:27-31`，构造器 `loopback()` `:34`、`exact()` `:41`、`local_default()` `:55`、`file_origins()` `:59`；判定 `origin_allowed` `:67-98`。
- `enforce_websocket_origin` `:130-149`：非法 Origin 返 `403`（`:138`），随后**强制改写 Origin 为 `http://goose.local`**（`:142-145`）再交给上游——这是为 WebView/本地文件页设计的妥协（注释 `:21-23`）。
- 认证：`X-Secret-Key` 头或 `token` query（`auth.rs:20-29`），不匹配 `401`（`:34`）。
- CORS：`acp_cors_layer` `:151-172`；**辅助路由用 `allow_origin(Any)`**（`:177-186`，覆盖 `/health` `/status` 与 MCP App proxy）。
- 路由：`/acp`（POST/GET/DELETE + WS）、`/health`、`/status`、`/mcp-app-proxy`、`/mcp-app-guest`（`transport/mod.rs:103`、`:242`、`:243`；`mcp_app_proxy.rs:386-389`）。

> 已知边界（与 [goose-capability-analysis.md](../goose-capability-analysis.md) 第 2.5 节实测一致）：`/health`、`/status` 无认证且 CORS 全开。apiarist 已裁定不做浏览器视图（U8），整套 Origin/CORS 策略在 apiarist **不再需要**（`跳过`）。

## 5. 状态与配置

### 5.1 `session/session_manager.rs`（5,836 行，唯一状态库）

| 符号 | 位置 | 注释 |
|---|---|---|
| `CURRENT_SCHEMA_VERSION = 18` / `DB_NAME = "sessions.db"` | `session_manager.rs:32-35` | schema 版本与库名 |
| `Session` 结构 | `:76-119` | 38 个字段：id、working_dir、name、session_type、`extension_data`、usage/accumulated_usage、accumulated_cost、schedule_id、recipe、`conversation`、`goose_mode`、`archived_at`、`project_id`/`parent_session_id`、`system_prompt_override`、`container` 等 |
| `SessionType` | `:62-71` | 7 种：`User`(默认) / `Scheduled` / `SubAgent` / `Hidden` / `Terminal` / `Gateway` / `Acp` |
| `SessionStorage` | `:846-850` | `pool: OnceCell<Pool<Sqlite>>` + `session_dir` + `action_required` |
| `pool()` | `:1113-1138` | 库路径 **`{Paths::data_dir()}/sessions/sessions.db`**（`:1116`）；WAL `:1099`、`busy_timeout 30s` `:1098`、`foreign_keys` `:1097` |
| 启动竞态防护 | `:1119-1134` | bootstrap 池 `max_connections(1)`，先查 `schema_version` 表，再迁移或建表 + 导入旧数据 |
| `create_schema` | `:1140-1293` | 整段 `BEGIN IMMEDIATE`（`:1153`），建 9 张表 + 索引 |
| `run_migrations` / `apply_migration` | `:1409-1432` / `:1469-1789` | 逐版本 `ALTER TABLE ADD COLUMN` + 补表补索引；未知版本 `bail!`（`:1787`） |
| `add_message` | `:511-513` → `:2218-2261` | **单条消息一事务**（`BEGIN IMMEDIATE` `:2220`），整条 Message 序列化进 `content_json` |
| `record_usage_metrics` | `:583-594` → `:2671-2759` | 同事务内三步：补 `carried_forward` 差额（`:2682-2717`）→ 更新 sessions 累计（`:2719-2753`）→ 写 `usage_ledger`（`:2755`） |
| `delete_session` | `:2600-2636` | **硬删除**：messages/usage_ledger/session_tags/sessions 四表同事务 DELETE（`:2614`、`:2619`、`:2624`、`:2629`） |
| `archived_at` | `:106`、列 `:1200`、迁移 `:1657` | **仅手动归档标记**，唯一写入点 `acp/server/manage_sessions.rs:243`；无自动冷归档 |
| `export_session` / `export_session_markdown` / `export_session_to_html` / `import_session` | `:596-617` | JSON/Markdown/自包含 HTML 导出 + 外部格式导入 |
| `get_conversation` | `:2180-2215` | 从 `messages` 表重建会话对话（`conversation` 不落库为列） |

**SQLite 表清单**：`sessions`（`:1173-1206`）、`messages`（`:1214-1224`）、`usage_ledger`（`:1232-1245`）、`session_tags`（`:1794-1802`）、`provider_inventory_entries`（`providers/inventory/mod.rs:1220`）、`provider_inventory_models`（`:1237`）、`threads`（`:1611`）、`thread_messages`（`:1625`）、`schema_version`（`:1157`）。

### 5.2 `config/`

| 符号 | 位置 | 注释 |
|---|---|---|
| `Config::global()` | `config/base.rs:426-428` | 全局单例（`OnceCell` `:152`） |
| 配置路径分层 | `base.rs:203-207`、`config/paths.rs:48-54` | 系统级 → 附加文件 → 用户级，后者优先；默认 `~/.config/goose/config.yaml`；`GOOSE_PATH_ROOT` 可改根（`paths.rs:40-46`） |
| `get` / `set` / `get_param` / `set_param` | `base.rs:737-743` / `:746-755` / `:773-790` / `:860` | 读写的公共面 |
| 环境变量优先级 | `base.rs:774-778` | 非密钥：同名大写环境变量 → 配置文件；密钥：环境变量 → 系统钥匙串 → `secrets.yaml` |
| `save_values` | `base.rs:639-676` | 临时文件 + `lock_exclusive`（`:661`）+ `sync_all` + `rename` 原子替换（`:672`） |
| `SecretStorage::{Keyring, File}` | `base.rs:131-139` | 密钥存储二选一；`GOOSE_DISABLE_KEYRING` `:219-223` |
| 凭据文件保护 | `providers/private_file.rs:90`、`:105-121`、`:240-257` | **Windows 用 SDDL `"D:P(A;;FA;;;OW)"`**（仅 OWNER 完全控制）+ 受保护 DACL；Unix `0o600` |
| `PermissionManager` | `config/permission.rs:37-40` | 权限文件 `permission.yaml`（`:13`），单例（`:62-64`） |
| `register_declarative_providers` | `config/declarative_providers.rs:414` | 声明式（YAML）自定义 provider |

### 5.3 `context_mgmt/` 与 token 预算

| 符号 | 位置 | 注释 |
|---|---|---|
| `DEFAULT_AUTO_COMPACT_TOKEN_LIMIT = 225_000` | `context_mgmt/mod.rs:25` | 自动压缩 token 上限 |
| `DEFAULT_COMPACTION_THRESHOLD = 0.8` | `crates/goose-context-management/src/lib.rs:32` | 压缩阈值（上下文占用比例） |
| `auto_compact_threshold` | `context_mgmt/mod.rs:30-41` | 可被 `GOOSE_AUTO_COMPACT_THRESHOLD` / `GOOSE_AUTO_COMPACT_TOKEN_LIMIT` 覆盖 |
| `check_if_compaction_needed` | `context_mgmt/mod.rs:272-322` | 触发判定：provider 自管上下文则跳过（`:278`）；当前 token 优先取 `session.usage.total_tokens`（`:297`），缺失才用 TokenCounter 累加可见消息（`:304`） |
| `compact_messages` | `context_mgmt/mod.rs:117-255` | 保留最近一条 user 消息（`:143`）、旧消息置**不可见**（`:189-193`）、摘要标 `compaction_summary`（`:195`） |
| `save_compacted_conversation` | `session_manager.rs:2312-2366` | 压缩落库：对已有消息只 `UPDATE metadata_json` 改可见位（`:2337-2344`） |
| `TokenCounter` | `token_counter.rs:10` | tiktoken `CoreBPE` + LRU 1024 缓存（`:12-13`），`TOKENS_PER_MESSAGE=4`（`:14`） |
| `crates/goose-context-management/` | 独立 crate | 提供 trait 与算法：`CompactionModel`（`model.rs:13`）、`TokenEstimator`（`model.rs:23`）、`Templates`（`templates.rs:19`）、`summarize`（`summarize.rs`）；goose 侧只做 provider 适配 + 阈值 + 落库 |

> 重要区分：goose 的 compaction 是**上下文可见性治理**（旧消息软隐藏），**不是文件资产治理**。

## 6. 模型面：`providers/`

### 6.1 三层结构

| 层 | 位置 | 职责 |
|---|---|---|
| **类型与协议** | `crates/goose-provider-types/` | `Provider` trait、Message/Conversation、Usage、GooseMode、格式适配、canonical 模型注册表 |
| **实现库** | `crates/goose-providers/`（27 文件） | OpenAI / OpenRouter / Anthropic / Databricks / Azure Foundry / Google / Ollama / Snowflake / Live 等具体厂商实现 + `api_client.rs` |
| **goose 内集成** | `crates/goose/src/providers/`（65 文件） | 注册表、厂商私有登录（OAuth/CLI）、外部 CLI 包装、toolshim、inventory |

### 6.2 `Provider` trait（`crates/goose-provider-types/src/base.rs:532`）

| 方法 | 行号 | 注释 |
|---|---|---|
| `get_name` | `:534` | provider 名（也是注册键） |
| `provider_session_id` / `resume` | `:536` / `:540` | 服务端会话续接（部分 provider 有） |
| **`stream`** | `:545-551` | **主方法**，所有 provider 必须实现；返回 `MessageStream` |
| `complete` | `:553-562` | 默认实现：走 `stream` 再 `collect_stream` |
| `get_context_limit` | `:569-573` | 解析有效上下文上限，override 优先 |
| `retry_config` | `:575-577` | 重试策略 |
| `fetch_supported_models` / `fetch_supported_model_info` / `fetch_model_info` | `:579` / `:583` / `:592` | 模型清单 |
| `fetch_recommended_models` | `:604-` | 按 canonical 注册表过滤；`skip_canonical_filtering()`（`:596`）可跳过 |

### 6.3 注册表（`crates/goose/src/providers/init.rs`）

- `init_registry` `:57`；显式注册约 **36 个**（`register` / `register_with_inventory`，`:64-183`），例如 Anthropic `:68`、Bedrock `:79`、Codex `:99`、ClaudeCode `:90`、CursorAgent `:100`、Google `:126`、OpenAI `:160`、OpenRouter `:164`、Xai `:182`。
- `register_with_inventory` 额外挂「模型清单刷新」能力（`provider_registry.rs:142`）；`register_with_name` 支持改名注册（`:189`）。
- 声明式 provider：`load_custom_providers_into_registry` `:232` → `register_declarative_providers`（`config/declarative_providers.rs:414`）。
- `ProviderRegistry`：`provider_registry.rs:122`；`ProviderEntry` `:29`（`session_bound` `:53`、`runs_own_tool_loop` `:57`、`toolshim_enabled` `:73`）。
- 厂商 cleanup 钩子：`init.rs:191-223`（GitHub Copilot、Kimi、MuseCode、ChatGptCodex、GeminiOAuth、XaiOAuth、HuggingFace）。

### 6.4 格式适配层

- `crates/goose-provider-types/src/formats/`：`openai.rs`(248 KB)、`openai_responses.rs`(137 KB)、`anthropic.rs`(137 KB)、`databricks.rs`(78 KB)、`google.rs`(71 KB)、`snowflake.rs`(27 KB)、`ollama.rs`(16 KB)。
- `crates/goose/src/providers/formats/`：`bedrock.rs`(67 KB)、`gcpvertexai.rs`、`mod.rs`。
- 作用：把内部统一的 `Message` / `Tool` 模型翻译成各家 API 的请求体与流式事件。

### 6.5 toolshim（`crates/goose/src/providers/toolshim.rs`，82 KB）

给**没有原生工具调用能力**的模型兜底：把工具定义转成文本提示、用解释器模型把文本还原成结构化工具调用。开关 `GOOSE_TOOLSHIM`（`:861-862`）、`GOOSE_TOOLSHIM_OLLAMA_MODEL`；解释器实现 `OllamaInterpreter`（`:875`）/ `LocalInterpreter`（`:881`，本地 llama.cpp）；`convert_tool_messages_to_text`（`:1219`）把 ToolRequest/ToolResponse 转成纯文本；`sanitize_residual_markers`（`:833`）清理残留标记。

### 6.6 凭据与鉴权

- API key 读取路径：`providers/provider_secrets.rs`、`config/base.rs:687-701`（`all_secrets`）。
- OAuth：`providers/oauth.rs`(42 KB)、`oauth_device_flow.rs`(21 KB)、`gemini_oauth.rs`、`xai_oauth.rs`、`gcpauth.rs`、`huggingface_auth.rs`；命令式授权 `command_auth.rs`。
- 凭据落盘保护见 §5.2（`private_file.rs`）。

### 6.7 外部 CLI 包装类 provider（apiarist 跳过）

`codex.rs`(52 KB)、`chatgpt_codex.rs`(48 KB)、`claude_code.rs`(72 KB)、`gemini_cli.rs`、`cursor_agent.rs`、`kimicode.rs`、`muse_code_def.rs`、`amp_acp.rs`、`claude_acp.rs`、`codex_acp.rs`、`copilot_acp.rs`、`pi_acp.rs`——把外部 CLI 或外部 ACP agent 当 provider。

> 注意 `crates/goose/src/providers/codex.rs:92-93` 的 `--yolo`（= `--dangerously-bypass-approvals-and-sandbox`）出现在这条**外部 CLI 路径**上，与 goose 自身 ACP 链路的 `Auto = AllowOnce` 不是同一机制（[goose-capability-analysis.md](../goose-capability-analysis.md) 第 4.6 节已指出）。

## 7. 权限、审批与安全

| 符号 | 位置 | 注释 |
|---|---|---|
| `GooseMode` | `crates/goose-provider-types/src/goose_mode.rs:22-32` | `Auto`（**默认** `:23-25`）/ `Approve` / `SmartApprove` / `Chat` |
| `PermissionManager` | `config/permission.rs:37-40` | 权限持久化；`get_user_permission` `:77`、`apply_tool_annotations` `:91-107` |
| `ToolInspectionManager::inspect_tools` | `tool_inspection.rs:75-119` | 检测器统一入口；**任一检测器 `Err` 即 fail-open 跳过该检测器**（`:107-114`） |
| 检测器注册顺序 | `agents/services.rs:558-576` | security → egress → adversary → permission → repetition |
| `PermissionInspector::inspect` | `permission/permission_inspector.rs:144-` | **模式判定核心**：`Chat`→放行（`:160`）；**`Auto`→`InspectionAction::Allow`（`:161`，reason 见 `:200-201`）**；`Approve/SmartApprove`→走用户权限与只读注解（`:164-190`）；默认需审批（`:192-193`） |
| `process_inspection_results` | `permission_inspector.rs:73-131` | 无权限结果时**默认 needs_approval**（`:110-113`，局部 fail-closed） |
| `apply_inspection_results_to_permissions` | `tool_inspection.rs:170-261` | Deny 覆盖 allow（`:214-232`）、RequireApproval 移出允许集（`:233-251`） |
| `GooseToolApproval::check` | `agents/state_machine/tool_approval.rs:32-106` | 判定 → `ApprovalDecision::{Allow,Deny,Ask}`（`:74-105`） |
| `ToolApprovalOperation::check_new_calls` | `crates/goose-agent/src/tool_approval.rs:94-131` | `Ask`→生成 `confirmation_request`（`:121-123`）；`AlwaysAllow/AlwaysDeny` 写回权限表（`:108-126`） |
| `permission_judge.rs` | `permission/permission_judge.rs:145-193` | SmartApprove 的 LLM 只读判定 `detect_read_only_requests` |
| `permission_store.rs` | `permission/permission_store.rs:23-28` | **疑似死代码**：除 `permission/mod.rs:3,10` re-export 外全仓无引用（Grep 确认） |
| `HookEvent` 12 类 | `hooks/mod.rs:54-67` | `PreToolUse / PreToolUseResult / PostToolUse / PostToolUseFailure / SessionStart / SessionEnd / UserPromptSubmit / BeforeReadFile / AfterFileEdit / BeforeShellExecution / AfterShellExecution / Stop` |
| `HookManager` | `hooks/mod.rs:423`、`:470`、`:510`、`:613` | 加载、存在性、触发、收集横幅 |
| `security/adversary_inspector.rs` | `:446-459` | **fail-open**：审查失败→Allow；需 `adversary.md` 才启用（`:90-92`） |
| `security/egress_inspector.rs` | `:356-383` | **仅记录不阻断**（`action="LOG"`），产出 Allow |
| `security/security_inspector.rs` | `:22-46` | 仅 `is_malicious && should_ask_user` 才要求审批；prompt-injection 检测默认关闭（`security/mod.rs:54`） |
| `tool_monitor.rs` `RepetitionInspector` | `:99-134` | 可产出 Deny，但 `services.rs:576` 用 `RepetitionInspector::new(None)`，`max_repetitions=None` 时直接放行（`:59-63`）→ **实际不阻断** |

## 8. 外围模块速查

| 模块 | 规模 | 职责 | 关键符号 |
|---|---|---|---|
| `recipe/` | 5,009 | YAML/JSON 声明式任务模板与子配方 | `Recipe` `recipe/mod.rs:43`、`from_file_path` `:318` |
| `scheduler/` | 1,973 | cron 定时触发 recipe 会话 | `Scheduler` `scheduler/mod.rs:7`、`get_default_scheduled_recipes_dir` `common.rs:100` |
| `skills/` | 2,647 | `SKILL.md` 发现 + 运行时 MCP 客户端 | `discover_skills` `skills/mod.rs:438`、`SkillDirectory{writable}` `:310-315` |
| `plugins/` | 2,577 | 第三方插件安装/更新 | `install_plugin` `plugins/mod.rs:153` |
| `hints/` | 2,462 | 加载 `.goosehints` 等目录提示 | `load_hint_files` `hints/load_hints.rs:232` |
| `slash_commands/` | 1,066 | 聊天内 `/` 命令注册 | `list_builtin_commands` `slash_command.rs:8` |
| `prompts/` | 7 个 md | 内置提示词：`system.md`、`permission_judge.md`、`session_name.md`、`subagent_system.md`、`tiny_model_system.md`、`apps_create.md`、`apps_iterate.md` | `prompt_template.rs:9-46`（`TEMPLATE_REGISTRY` 9 项） |
| `goose_apps/` | 890 | MCP App / 生成式 HTML 应用元数据 | `GooseApp` `goose_apps/app.rs:18` |
| `gateway/` | 4,329 | Telegram 等聊天平台接入 + 配对 | `create_gateway` `gateway/mod.rs:95-100`（仅 `"telegram"` `:97`）、`TelegramGateway` `telegram.rs:604` |
| `live_voice/` | 2,697 | 实时语音会话（feature `live-voice`） | `live_voice/mod.rs`（私有模块 `lib.rs:27`） |
| `dictation/` | 2,373 | 本地 Whisper 听写 | `dictation/whisper.rs`（50 KB） |
| `otel/` `tracing/` `posthog.rs` | 2,423+604 行 | OpenTelemetry 导出、Langfuse tracing、PostHog 遥测 | `otel/otlp.rs`、`posthog.rs` |
| `oauth/` | 1,007 | MCP 扩展 OAuth 回调流程 | `oauth_flow` `oauth/mod.rs:305`、`StaticOAuthClientConfig` `:146` |
| `checks/` | 919 | review checks 解析 | `checks/mod.rs:1-6` |
| `sources.rs` | 2,164 | 文件型 source CRUD + 上下文注入 | `parse_frontmatter` `:20`、`project_working_dirs` `:258` |

## 9. 其他 crate

| crate | 规模 | 职责 | apiarist 关系 |
|---|---|---|---|
| `goose-cli` | 48 文件 | CLI 交付层，3 个 bin：`goose` / `generate_manpages` / `mcp_conformance_driver` | 跳过（形态不同） |
| `goose-agent` | 24 文件 | 状态机协议层 | **继承（最高优先）** |
| `goose-provider-types` | 40 文件 | provider 类型、消息模型、格式适配 | 继承（抽象与消息模型） |
| `goose-providers` | 27 文件 | 厂商实现 + `api_client` | 继承（HTTP 客户端层） |
| `goose-context-management` | 12 文件 | 压缩算法与模板 | 继承（思路） |
| `goose-mcp` | 12 文件 | 4 个内置 MCP server + 浏览器可视化模板 | 跳过 |
| `goose-acp-macros` | 2 文件 | `#[custom_methods]` 过程宏 | 继承（思路，apiarist 自研分发） |
| `goose-sdk` | 34 文件 | GDK + uniffi 绑定（Python/Kotlin） | 跳过 |
| `goose-sdk-types` | 7 文件 | `_goose/*` wire types | 跳过 |
| `goose-roaming` | 17 文件 | iroh P2P 漫游 | 跳过 |
| `goose-local-inference` | 25 文件 | 本地 llama.cpp / Whisper / MLX | 跳过（U4 冲突） |
| `goose-download-manager` | 3 文件 | 模型/文件流式下载 | 跳过 |
| `goose-test` / `goose-test-support` | 7+8 文件 | 测试捕获与夹具 | 跳过 |

## 10. 残留、陷阱与「按文件名会扑空」的地方

| 位置 | 事实 | 对读者的含义 |
|---|---|---|
| `agents/tool_execution.rs:164` | 空的 `impl StateMachineServices {}`；文件只剩 `ToolCallContext`(`:33`)、`ToolCallResult`(`:95`)、`tool_stream`(`:123`)、`DECLINED_RESPONSE`(`:151`) | 工具执行真实逻辑在 `state_machine/ops_toolcalling.rs` |
| `permission/permission_store.rs` | 全仓无调用点 | 疑似死代码，不值得深读 |
| `agents/state_machine/mod.rs:5-6` | 注释仍写「configuration is part of `Agent::reply`」 | 注释沿用旧名，实现已是状态机 |
| `providers/utils-to-move.md` | 目录中留有 markdown 存根 | 上游自身的技术债，忽略 |
| 全仓 `Agent` 结构体 | 不存在 | 不要按 `Agent::new` 找入口 |
| `agents/reply_parts.rs` | 不是循环，是纯函数库 | 找「回复主循环」不要在这里找 |
| `crates/goose/src/acp/templates` | 不存在 | 模板在 `crates/goose-mcp/src/autovisualiser/templates/` |
| `acp/provider.rs` | 是「把外部 ACP agent 当 provider」，不是 ACP server 主体 | server 主体在 `acp/server.rs` |

## 11. 关联

[INDEX.md](INDEX.md) · [02-business-flows.md](02-business-flows.md) · [03-core-and-drop.md](03-core-and-drop.md) · [upstream.md](../upstream.md) · [goose-capability-analysis.md](../goose-capability-analysis.md)
