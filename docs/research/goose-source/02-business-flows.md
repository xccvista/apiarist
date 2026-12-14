# 02 · goose 业务流程（端到端调用链）

日期：2026-11-09 · 状态：分析文档（`FACT/A`，源码可回读） · 路径基准：`reference/goose/`
关联：[INDEX.md](INDEX.md) · [01-module-annotations.md](01-module-annotations.md) · [03-core-and-drop.md](03-core-and-drop.md)

---

## 0. 阅读说明

- 每条流程给：**触发点 → 步骤链（函数名 + `路径:行号`）→ 关键分支 → 边界与失败处理**。
- 流程 1–3 是「必须看懂的三条主线」；流程 4–8 是「看懂就够用」的次主线；流程 9–10 是「跨形态差异」。
- 所有 `路径:行号` 均可在 `reference/goose/` 下直接回读。

---

## 1. 流程 A：进程启动（三形态共用一套内核）

### A1. CLI 形态（`goose` / `goose session` / `goose run`）

| # | 位置 | 动作 |
|---|---|---|
| 1 | `crates/goose-cli/src/main.rs:37` | `fn main()`；**无 `#[tokio::main]`**，改用 `std::thread::Builder` 起 8 MB 栈线程（`:41-44`）内建 multi-thread runtime（`:45-48`） |
| 2 | `main.rs:19-32` | `run()`：`setup_logging`（`:20`）→ 可选 `model_catalog::initialize()`（`:24-25`）→ `cli().await`（`:27`）→ 可选 `shutdown_otlp()`（`:29-32`） |
| 3 | `crates/goose-cli/src/cli.rs:2824-2828` | `cli()`：`Cli::parse()`（`:2828`） |
| 4 | `cli.rs:2837-3004` | 21 变体 `match` 分发；`None` → `handle_default_session()`（`:3003`） |
| 5 | `cli.rs:2900` → `:2027` | `handle_interactive_session` → `build_session`（`:2102`） |
| 6 | `crates/goose/src/session/builder.rs:647` → `:663` | `build_session` → `try_build_session`：`StateMachineServices::with_config`（`:668`）→ `resolve_provider_and_model`（`:690`）→ `resolve_session_id`（`:703`） |
| 7 | `cli.rs:2131` → `crates/goose/src/session/mod.rs:586` | `session.interactive(None)` → `emit_session_start`（`:587`）→ `run_interactive`（`:593`）→ `emit_hook(SessionEnd)`（`:595-597`） |

> 非交互形态（`goose run`）：`cli.rs:2922` → `handle_run_command`（`:2277`）→ `session.headless(contents)`（`:2355`）→ `session/mod.rs:1333`：`Message::user().with_text`（`:1334`）→ `process_message(..., false)`（`:1335-1337`）→ `emit_hook(SessionEnd)`（`:1338-1340`）。

### A2. ACP stdio 形态（`goose acp` / `goose-acp` bin）

| # | 位置 | 动作 |
|---|---|---|
| 1 | `crates/goose/src/acp/server.rs:2663` | `run(builtins, enable_scheduler)`：`stdin().compat()` / `stdout().compat_write()`（`:2666-2667`） |
| 2 | `server.rs:2669-2678` | `AcpServer::new(AcpServerFactoryConfig{..})`（定义 `acp/server_factory.rs:15`、`:27`、`:35`） |
| 3 | `server.rs:2671` | `AcpBuiltinSelection::from_requested(builtins)` |
| 4 | `server.rs:2679` | `server.create_connection().await`（`server_factory.rs:90`）——内部**惰性**建 `StateMachineServices`（`server_factory.rs:51-88`，`OnceCell` `:30`） |
| 5 | `server.rs:2680` → `:2610` | `serve(connection, incoming, outgoing)`：`ByteStreams::new`（`:2626`）+ `SacpAgent.builder().name("goose-acp")`（`:2619-2627`） |

### A3. ACP HTTP/WS 形态（`goose serve`）

| # | 位置 | 动作 |
|---|---|---|
| 1 | `cli.rs:2869` → `:1774` | `handle_serve_command`：`AcpBuiltinSelection`（`:1799`）、读 `ADDITIONAL_AGENT_SOURCE_ROOTS`（`:1801-1811`） |
| 2 | `cli.rs:1813-1820` | `Arc::new(AcpServer::new(..))` |
| 3 | `cli.rs:1821-1835` | 认证装配：`GOOSE_SERVER__SECRET_KEY` 或 `dangerously_unauthenticated`（`generate_serve_secret_key` `:1848`） |
| 4 | `cli.rs:1849-1857` | 启动调度器；`#[cfg(roaming)]` 起 P2P 分享 |
| 5 | `cli.rs:1858-1863` → `acp/mod.rs:10-11` | `create_router(server, secret_key, require_token, additional_allowed_origins)` |
| 6 | `cli.rs:1876-1908` | TLS 分支 `axum_server::bind_rustls`（`:1887`）/ `bind_openssl`（`:1892`）；明文 `TcpListener::bind`（`:1907`）+ `axum::serve`（`:1908`） |

> 形态差异只有**传输层**：A1/A2/A3 最终都收敛到同一个 `StateMachineServices::reply`。这是 apiarist「内核定型、视图可换」可以直接借鉴的结构事实。

---

## 2. 流程 B：ACP 会话建立与请求路由

### B1. 方法路由（`crates/goose/src/acp/server/dispatch.rs`）

`AcpConnectionHandler` 实现 `HandleDispatchFrom<Client>`（`dispatch.rs:4-511`），用 `MatchDispatchFrom::new(message,&cx)`（`:30`）做类型化分派；整链 `Box::pin` 以避免 ~85 KB 状态机爆栈（`:17-19` 注释）。

| ACP 方法 | dispatch | handler |
|---|---|---|
| `initialize` | `:31-35` | `server.rs:1752-1804`（探测客户端能力 `:1758-1779`，返回 `AgentCapabilities` `:1781-1796`） |
| `authenticate` | `:37-41` | 空实现，直接回 `AuthenticateResponse::new()` |
| `session/new` | `:43-78` | `server.rs:1806-1812` → `server/new_session.rs:40` |
| `session/load` | `:80-122` | `server.rs:2226-2232` → `server/load_session.rs`（重放历史通知 `:49`/`:182`/`:205`） |
| `session/prompt` | `:124-141` | `server.rs:2234` |
| `session/cancel` | `:143-147` | `server.rs:2366-2383`（取 `runs().agent_cancel_token` `:2373` → `cancel()` `:2377`） |
| `set_mode` | `:359-387` | `server.rs:2475`（响应前先发 `CurrentModeUpdate` `dispatch.rs:370-376`） |
| `set_config_option` | `:149-357` | 按 `config_id` 分派 provider/mode/model/thinking_effort（`:168-193`）→ `server.rs:2385`/`:2389`/`:2496` |
| 列表/删除/关闭/fork | `:389-470` | `server.rs:2584`/`:2600`/`:2576` 等 |
| 自定义 `_goose/*` | `:472-506` `.otherwise` → `custom_dispatch.rs:6-31` → 宏生成的 `handle_custom_request` | `custom_dispatch.rs:33`–`:913`（111 个方法） |

### B2. `session/new` 之后的副作用

- `server/new_session.rs:40` 建会话（底层 `SessionManager::create_session`）。
- 响应返回后异步发**会话初始化通知**（`dispatch.rs:52-62` → `acp/response_builder.rs:498`、`:502`，含 `build_config_options`）。
- `session/load` 会**重放**历史通知与权限（`load_session.rs:49`、`:182`、`:205`、`:232`）——apiarist 的「批准不重放」原则（[architecture.md](../../architecture.md) 第 3 节）在此处正好相反，读源码时需注意语义差异。

---

## 3. 流程 C：一轮对话主流程（**最关键**）

### C1. 完整调用链

```
ACP 侧:  session/prompt
  └ server.rs:2234 on_prompt
     ├ server.rs:2242-2243  生成 run_id 与 CancellationToken
     ├ server.rs:2245       open_session
     ├ server.rs:2246       start_active_run
     ├ server.rs:2279       convert_acp_prompt_to_message
     ├ server.rs:2284-2288  构造 SessionConfig{id, schedule_id, max_turns}
     ├ server.rs:2290-2292  services.reply(user_message, session_config, Some(cancel_token))
     │  └ agents/services.rs:813  reply
     │     └ services.rs:826      start_reply
     │        └ services.rs:941   turn
     │           └ services.rs:1039  run_machine
     │              ├ services.rs:1087  provider.resume(saved_provider_session_id)
     │              ├ services.rs:1104  get_context_limit()
     │              ├ services.rs:1109  create_state_machine()
     │              └ services.rs:1127  run_goose(&machine, &session_manager, &hook_manager, &session_id, &emit)
     │                 └ agents/state_machine/session.rs:334 runtime.load
     │                    └ session.rs:335  run_turn_start_hooks
     │                    └ session.rs:361  machine.run(&runtime, session_id, emit)
     │                       └ crates/goose-agent/src/machine.rs:238  loop { load → step → apply }
     │                          └ machine.rs:239  step(&session, emit)
     │                             ├ machine.rs:159  按 steps 顺序遍历
     │                             ├ machine.rs:161  每步前检查取消
     │                             ├ machine.rs:181  tokio::select! 与取消竞争
     │                             ├ machine.rs:195  首个 Applied 立即返回
     │                             └ machine.rs:211  全部 NotApplicable → Yielded
     └ server.rs:2304-2305  forward_agent_stream(cx, ..., stream)
```

### C2. 每一步的关键动作

| 步骤 | 位置 | 动作与分支 |
|---|---|---|
| 入口埋点 | `services.rs:798-812` | `#[instrument]`，返回前过滤 `user_event`（`:327-339`、`:832-836`） |
| 轮次互斥 | `services.rs:896-905` | `try_start_turn()` 取 `turn_guard`，并发轮次被拒 |
| **用户消息落库** | `services.rs:916-918` | `session_manager.add_message(&session_config.id, &user_message)`——**在推理之前** |
| 异步命名 | `services.rs:920-939` | 会话自动命名（异步） |
| 确认重入 | `services.rs:1019-1067` | 跑完机器后若收集到 `tool_confirmation_request_ids`（`:1044-1047`）则 `wait_for_all_confirmation_answers`（`:1054-1059`）并**重跑机器**；否则 `break`（`:1050-1052`） |
| 轮次收尾 | `services.rs:1063-1064` | 清确认状态 + `TurnEnd::finish()`（`:1377`，`Drop` 兜底 `:1383-1393`） |
| 事件优先 | `services.rs:1136-1142` | `tokio::select! biased` 优先吐事件，避免被长任务饿死 |
| 上下文装配 | `crates/goose-agent/src/machine.rs:138-152` | `collect_inference_input()` 汇总 `inference_tools` / `prompt_parts` / `moim_parts`；**重名工具直接 bail**（`:97`） |
| 工具过滤 | `agents/reply_parts.rs:184` | `prepare_inference_tools`（`is_tool_visible_to_model` `:519`） |
| 系统提示 | `agents/state_machine/inference_preparation.rs:63` | `PromptManager::build_system_prompt` |
| turn-context | `inference_preparation.rs:76-84` | `moim::turn_context_event()` 注入 |
| 推理执行 | `crates/goose-agent/src/inference.rs:450-627` | `should_infer`（`:331-340`：末条为 User/Tool 才推理）→ `messages_for_provider`（`:259-289`）→ `fix_conversation`/`merge`（`:501-506`）→ `provider.stream`（`:512-520`）→ chunk 回灌（`:554-570`）→ **空响应重试 ≤3 次**（`:78`、`:510-604`） |
| provider 包装 | `agents/state_machine/ops_llm.rs:148-206` | `prepare_tools_for_provider`（`reply_parts.rs:213`）→ `stream_response_from_provider`（`reply_parts.rs:249`）→ 工具名恢复与参数 coerce（`reply_parts.rs:105`、`ops_llm.rs:96-104`） |
| 工具执行 | `agents/state_machine/ops_toolcalling.rs:823-991` | `pending_advertised_tool_requests`（`:830`）→ `dispatch_tool_call`（`:296-352`）→ `lease.call`（`:323-329`，带取消令牌 `:327`/`:931`）→ `tool_stream` 合并多路（`:937-950`）→ `take_batch`（`:987-990`） |
| 效果落库 | `agents/state_machine/session.rs:53-177` | `apply_effects`：`AppendMessage`→`add_message`（`:66-67`）、`ReplaceConversation`→`replace_conversation`（`:69-76`）、`CompactConversation`→`save_compacted_conversation`（`:78-90`）；**先持久化再 emit**（`:143-175`，注释 `:147`） |
| 轮次终止 | `crates/goose-agent/src/operation.rs:76-87` + `ops_maxturns.rs:53-67` | `ends_turn()`：末条 assistant 且无 ToolRequest/ActionRequired；或 `max_turns` 达限 `yielded_with(MAX_TURNS_MESSAGE)` |

### C3. 终止条件汇总

| 条件 | 判据 | 位置 |
|---|---|---|
| 自然结束 | 末条 assistant 且无工具请求/待办 | `operation.rs:76-87` |
| 无需再推理 | 投影后末条是 User/Tool | `inference.rs:331-340` |
| 轮次上限 | `assistant_turn_count >= max_turns` | `ops_maxturns.rs:53-67` |
| 全部算子不适用 | `RunStatus::Yielded` | `machine.rs:211` |
| 取消 | `cancel.is_cancelled()` | `machine.rs:161-163`、`:181-192` |

### C4. 保护与上限（无一为数字型性能承诺，仅事实）

- `max_turns`：`services.rs:764`、`builder.rs:193`。
- 空响应重试 3 次：`crates/goose-agent/src/inference.rs:78`。
- Stop 钩子阻塞上限 8：`crates/goose-agent/src/stop_hook.rs:25`。
- `tool_call_cutoff`：`services.rs:770-772`。
- 并发会话上限 100：`services.rs:309`。
- **无显式递归深度上限**——是 `while` + 状态机重入，靠上述计数收敛。

---

## 4. 流程 D：工具调用与审批往返

### D1. 判定链

```
ToolExecutionOperation::run (ops_toolcalling.rs:823)
  └ ToolApprovalOperation::check_new_calls (goose-agent/src/tool_approval.rs:94)
       └ GooseToolApproval::check (agents/state_machine/tool_approval.rs:32)
            └ ToolInspectionManager::inspect_tools (tool_inspection.rs:75)
                 ├ security/security_inspector.rs:22
                 ├ security/egress_inspector.rs:356
                 ├ security/adversary_inspector.rs:446
                 ├ permission/permission_inspector.rs:144   ← 模式判定核心
                 └ tool_monitor.rs:99 (Repetition)          ← 实际不阻断
            └ apply_inspection_results_to_permissions (tool_inspection.rs:170)
       ├ Allow  → mark_executable(true)  (tool_approval.rs:117)
       ├ Deny   → 错误响应                (tool_approval.rs:118-120)
       └ Ask    → confirmation_request    (tool_approval.rs:121-123)
```

**模式短路点**（`permission/permission_inspector.rs:144-201`）：

| 模式 | 行为 | 行号 |
|---|---|---|
| `Chat` | 放行且不产出结果；工具执行算子内再短路一次（`ops_toolcalling.rs:893-914`） | `:160` |
| **`Auto`（默认）** | **直接 `InspectionAction::Allow`**，reason = "Auto mode - all tools approved" | `:161`、`:200-201` |
| `Approve` / `SmartApprove` | 走用户权限表；SmartApprove 追加只读注解与 LLM 判定 | `:164-190` |
| 默认兜底 | `RequireApproval` | `:192-193` |

### D2. 审批请求如何到客户端

| # | 位置 | 动作 |
|---|---|---|
| 1 | `agents/state_machine/session.rs:146-149` | `ActionRequired` 消息**先持久化后** emit 为 `AgentEvent::Message` |
| 2 | `agents/services.rs:996-1015` | 从事件里抽出 `request_id` 并 `turn_guard.register_request` |
| 3 | `acp/server.rs:1363-1381` | `ActionRequiredData::ToolConfirmation` → 组装 `PendingToolPermission`（结构 `:770`） |
| 4 | `acp/server.rs:1519` → `acp/server/tool_calls/conversion.rs:135` | `build_permission_tool_call_update` 生成 `ToolCallUpdate` |
| 5 | `acp/server.rs:1544-1552` | 四选项 `AllowAlways / AllowOnce / RejectOnce / RejectAlways` → `RequestPermissionRequest::new` |
| 6 | `acp/server.rs:1556-1558` | `cx.send_request(...)` + 回调注册 |
| 7 | `acp/server.rs:1559-1608` | `outcome_to_confirmation` → `PermissionDecision::from`（`acp/common.rs:55-65`）→ `Permission` |
| 8 | `acp/server.rs:1566-1568` | `services.submit_tool_confirmation(&session_id, &request_id, permission)`（定义 `agents/services.rs:634`） |
| 9 | `agents/services.rs:649-653` | `Permission::Cancel` 归一为 `DenyOnce`；决定落库 `:686-692` |
| 10 | `agents/services.rs:1054-1059` | 等待齐备后**重跑状态机**（轮次重入） |

### D3. 工具执行与结果回灌

| # | 位置 | 动作 |
|---|---|---|
| 1 | `ops_toolcalling.rs:290-294` | `resolve_lease` 定位扩展与工具 |
| 2 | `ops_toolcalling.rs:315` | `emit_extended_pre_hooks`：`BeforeShellExecution` / `BeforeReadFile`（`:116-130`） |
| 3 | `ops_toolcalling.rs:323-329` | `lease.call(...)`，传入 `cancellation_token`（`:327`） |
| 4 | `agents/extension_manager/lease.rs:600-655` | `resolve_tool`：精确查表 + **畸形工具名恢复**（`:605-622`）+ 可见性判定（`:642-648`） |
| 5 | `ops_toolcalling.rs:937-950` | `tool_stream` 合并多路流 |
| 6 | `ops_toolcalling.rs:968-990` | 收集结果 → `take_batch` → `AgentEvent::Message` + `applied(...)` |
| 7 | `ops_toolcalling.rs:173` | `recording_result` → `GooseEffect` → `apply_effects` 落库 |
| 8 | `agents/state_machine/post_tool_hook.rs:62-130` | `PostToolUse` / `PostToolUseFailure` / `AfterShellExecution` / `AfterFileEdit` |

---

## 5. 流程 E：上下文装配与压缩

| 阶段 | 位置 | 事实 |
|---|---|---|
| 触发判定 | `context_mgmt/mod.rs:272-322` | `provider.manages_own_context()` 为真则不压（`:278-280`）；否则按 `usage_ratio > threshold`（`:314-320`） |
| token 来源 | `context_mgmt/mod.rs:297-308` | 优先 `session.usage.total_tokens`；缺失才用 `TokenCounter` 累加**可见**消息 |
| 阈值来源 | `context_mgmt/mod.rs:30-53` | `GOOSE_AUTO_COMPACT_THRESHOLD` / `GOOSE_AUTO_COMPACT_TOKEN_LIMIT`；默认 0.8 / 225,000 |
| 执行 | `context_mgmt/mod.rs:117-255` | 保留最近一条 user 消息（`:143`）→ 摘要（`goose_context_management::summarize`，`:180-181`）→ 旧消息置 `agent_visible=false`（`:189-193`）→ 摘要标 `compaction_summary`（`:195-196`） |
| 落库 | `session_manager.rs:2312-2366` | 同事务；已有消息只 `UPDATE metadata_json` 改可见位（`:2337-2344`），新摘要 `INSERT`（`:2346-2356`） |
| 工具对压缩 | `context_mgmt/mod.rs:414-492` | `compute_tool_call_cutoff`、`tool_ids_to_summarize`、`summarize_tool_call`；批量 `TOOLCALL_SUMMARIZATION_BATCH_SIZE = 10`（`:27`） |
| 可见性模型 | `crates/goose-provider-types/src/conversation/message.rs:829-860` | `MessageMetadata.user_visible`（`:831`）/ `agent_visible`（`:833`）/ `compaction_summary`（`:850`） |

> 注意区分：这是**上下文预算治理**，与 apiarist 关注的**文件资产治理**不是同一件事（见 [03-core-and-drop.md](03-core-and-drop.md) 第 5 节）。

---

## 6. 流程 F：provider 流式调用链

| # | 位置 | 动作 |
|---|---|---|
| 1 | `crates/goose-agent/src/inference.rs:512-520` | `provider.stream(&model_config, &system, &messages, &tools)` |
| 2 | `agents/state_machine/ops_llm.rs:155-161` | `enrich_unclaimed_tool_errors` → `prepare_tools_for_provider`（`reply_parts.rs:213`）：按 `config.toolshim` 决定是否把工具转文本、是否改系统提示 |
| 3 | `agents/reply_parts.rs:264-276` | 投影可见消息（`agent_visible_messages`）→ `fix_conversation` → `merge_consecutive_messages_for_request` |
| 4 | `agents/reply_parts.rs:277-281` | toolshim 模式：`convert_tool_messages_to_text`（`providers/toolshim.rs:1219`） |
| 5 | `agents/reply_parts.rs:296-306` | 记遥测（`gen_ai_telemetry::record_request_params`） |
| 6 | `agents/reply_parts.rs:307-318` | `provider.stream(...)`（错误经 `enhance_model_error` 包装成流内错误，`:319-327`） |
| 7 | `agents/reply_parts.rs:330-` | 非自管上下文的 provider 走**瞬态错误重试**（`retry_config().transient_only()`） |
| 8 | `crates/goose-providers/src/openai.rs:858`（`stream`）、`:297`（`stream_for_model`）、`:367`（`stream_responses_payload`） | 厂商侧：构造请求体、发 HTTP、解析 SSE 分块 |
| 9 | `crates/goose-providers/src/api_client.rs:25`、`:252`、`:322` | `ApiClient` / `ApiRequestBuilder` / `http_client(TlsConfig)`：TLS、超时、默认头、查询参数 |
| 10 | `crates/goose-provider-types/src/formats/openai.rs`（248 KB）等 | 各家请求体/流事件与内部 `Message`/`Tool` 模型的互转 |
| 11 | `agents/state_machine/ops_llm.rs:190-205` | 回程：`prepare_tool_requests` 恢复工具名（`:96-104`）、参数 `coerce`（`:114`），assistant 消息附「已声明工具清单」操作注释（`:195-199`） |

**注册与选择**：`providers/init.rs:57` `init_registry` → `register` / `register_with_inventory`（`:64-183`，约 36 个）→ `create(name, extensions)`（`:274`）→ `ProviderRegistry::create`（`provider_registry.rs:371`）。声明式 provider 由 `register_declarative_providers`（`config/declarative_providers.rs:414`）注入。

---

## 7. 流程 G：消息持久化与事务边界

| # | 位置 | 事实 |
|---|---|---|
| 1 | `agents/services.rs:916-918` | 用户消息**先落库**（每条独立事务） |
| 2 | `agents/state_machine/session.rs:64-68` | assistant 文本 / toolRequest / toolResponse / thinking 作为 `Message.content` 的不同变体**逐条**落库（`MessageContentBlock` 11 变体，`message.rs:318-330`） |
| 3 | `agents/moim.rs:92-105` | turn-context 落库（`metadata.agent_only().with_turn_context()`） |
| 4 | `session_manager.rs:2218-2261` | 单条消息一个事务：`BEGIN IMMEDIATE`（`:2220`）→ `INSERT INTO messages`（`:2239-2252`，整条 Message 序列化进 `content_json` `:2248`）→ commit（`:2259`） |
| 5 | `session_manager.rs:2671-2759` | usage：同事务三步——补 `carried_forward`（`:2682-2717`）→ 更新 sessions 累计（`:2719-2753`）→ 写 `usage_ledger`（`:2755`） |
| 6 | `session_manager.rs:1099`、`:1098`、`:1097` | 连接级：WAL、`busy_timeout 30s`、外键开启 |
| 7 | `session_manager.rs:2227-2232`、`:2186` | 同秒消息排序：写入时 `created = max(message.created, MAX(created_timestamp))`，读取按 `(created_timestamp, id)` |

> **关键结论**：goose **没有**「一轮对话一个事务」，也**没有**跨会话写锁、写队列或 CAS 仲裁。并发保护只到「每条消息一个 SQLite 事务 + WAL」这一层（详见 [03-core-and-drop.md](03-core-and-drop.md) 第 5 节）。

---

## 8. 流程 H：扩展生命周期

| 阶段 | 位置 | 动作 |
|---|---|---|
| 选择 | `agents/extension_manager/mod.rs:991-1003` | `select()` 写 session 的 `enabled_extensions` |
| 启动（每轮 lazy） | `mod.rs:872-981` | 按传输分派；Stdio 注入 `AGENT_SESSION_ID`（`:957`） |
| 租约 | `mod.rs:845-870` | `session_lease()`：若 provider 自跑工具循环，则过滤掉 Stdio / StreamableHttp（`:860-864`） |
| 工具暴露 | `mod.rs:341-383` | 可见性过滤 + `"{key}__{name}"` 前缀（`:362-364`）+ `goose_extension` 元数据 |
| 调用 | `lease.rs:657-667` → `:600-655` → `:684-` | 解析 → 畸形名恢复 → 调用 |
| 释放 | `agents/services.rs:541-548` | `release()` |

---

## 9. 流程 I：取消与中断

| 触发 | 位置 | 动作 |
|---|---|---|
| ACP `session/cancel` | `acp/server.rs:2366-2383` | `runs().agent_cancel_token.cancel()`（`:2377`） |
| 令牌注入 | `agents/services.rs:817`、`:826`、`:1022`、`agents/state_machine_builder.rs:51`、`:219` | 取消令牌贯穿 reply → turn → machine |
| 步骤级检查 | `crates/goose-agent/src/machine.rs:161-163` | 每步前检查 |
| 执行竞争 | `machine.rs:181-192` | `tokio::select! biased` 与 `cancel.cancelled()` 竞争；记 `interrupted_step` |
| 工具调用取消 | `ops_toolcalling.rs:327`、`:931` | 取消令牌传给 MCP 调用 |
| 推理取消 | `crates/goose-agent/src/inference.rs:582` | 流式等待中退出 |
| 收尾补错 | `machine.rs:250-285`、`:74-88`、`:266-283` | 给未完成工具调用补 `interrupted` 错误响应，逐 step `finalize_cancellation` |
| 轮次守卫 | `agents/services.rs:1377-1393` | `TurnEnd::finish()` + `Drop` 兜底 |

---

## 10. 流程 J：ACP 事件流 → 客户端通知

`forward_agent_stream`（`acp/server.rs:2070-2224`）是总泵：

| 事件 | 位置 | 转成 |
|---|---|---|
| `AgentEvent::Message` → `Text` | `server.rs:1330`、`:1339` | `SessionUpdate::UserMessageChunk` / `AgentMessageChunk` |
| → `Thinking` | `server.rs:1354-1361` | `AgentThoughtChunk` |
| → `Image` | `server.rs:1400`、`:1424` | 图片 chunk |
| → `ToolRequest` | `server.rs:1341` → `:1469` → `tool_calls/conversion.rs:125` | `SessionUpdate::ToolCall`（`tool_call_notifier.rs:20-28`）+ 异步标题富化（`:1490-1496`） |
| → `ToolResponse` | `server.rs:1345` → `:1502` → `:1511` | `SessionUpdate::ToolCallUpdate`（`tool_call_notifier.rs:30-38`） |
| → `ActionRequired::ToolConfirmation` | `server.rs:1363-1381` | `RequestPermissionRequest`（见流程 D） |
| → `ActionRequired::Elicitation` | `server.rs:1382-1396` → `server/elicitation.rs:17` | `CreateElicitationRequestMessage`（`elicitation.rs:161-193`） |
| `AgentEvent::McpNotification` | `server.rs:2138` → `tool_notifications.rs:31` | `ToolCallUpdate` |
| `AgentEvent::MessageUsage` / `HistoryReplaced` | `server.rs:2146`、`:2172` | 仅当客户端声明支持 goose 自定义通知才发（`:2148-2153`、`:2174-2183`） |
| `AgentEvent::Usage` | `server.rs:2156` → `:2031` | 会话用量更新（失败仅告警 `:2169`） |

---

## 11. 一张表：一次会话里「什么落在哪里」

| 产物 | 落点 | 位置 |
|---|---|---|
| 会话元数据 | `sessions` 表 | `session_manager.rs:1173-1206` |
| 全部消息（含 thinking / toolRequest / toolResponse / turn-context） | `messages` 表，单条一事务 | `session_manager.rs:1214-1224`、`:2218-2261` |
| token 与成本 | `usage_ledger` 表 + sessions 累计列 | `session_manager.rs:1232-1245`、`:2671-2759` |
| 标签 | `session_tags` 表 | `session_manager.rs:1794-1802` |
| 压缩摘要 | 仍是 `messages` 行，靠 `metadata.agent_visible=false` 软隐藏 | `context_mgmt/mod.rs:189-196` |
| 工具权限决定 | `permission.yaml` | `config/permission.rs:13` |
| 会话密钥 | 系统钥匙串或 `secrets.yaml`（`0o600` / Windows 受保护 DACL） | `config/base.rs:131-139`、`providers/private_file.rs:90`、`:240-257` |
| 模型清单 | `provider_inventory_entries` / `provider_inventory_models` | `providers/inventory/mod.rs:1220`、`:1237` |
| **工具产生的文件** | **无任何记录**（无资产表、无审计表、无回收区） | 检索结论见 [03-core-and-drop.md](03-core-and-drop.md) 第 5 节 |
| **写入操作** | **无写意图登记、无写审计** | 同上 |

---

## 12. 关联

[INDEX.md](INDEX.md) · [01-module-annotations.md](01-module-annotations.md) · [03-core-and-drop.md](03-core-and-drop.md) · [goose-capability-analysis.md](../goose-capability-analysis.md) · [architecture.md](../../architecture.md) · [security.md](../../security.md)
