# 02 代码结构与模块组成

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：当前工作区与 Cargo 清单。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `FACT`（结构、签名均来自 2026-11-25 源码） |
| 目的 | 回答「代码由哪些 crate / 文件 / 模块组成，各自职责与接口是什么，新功能改哪里」 |
| 配套 | [01 总览](01-architecture-overview.md) · 后续 03–13 分册 |

---

## 1. 仓库布局

```text
apiarist/
├─ Cargo.toml                 # workspace：resolver 2，统一依赖与 edition
├─ crates/
│  ├─ apiarist-core/              # L1 内核库（被 CLI / 视图共用）
│  │  └─ src/
│  │     ├─ lib.rs            # 模块导出与分工声明
│  │     ├─ server.rs         # 进程入口：单实例、绑定、优雅停机
│  │     ├─ endpoint.rs       # WS 分发、方法实现、prompt 轮次与工具循环
│  │     ├─ client.rs         # 客户端：KernelGuard / Client / EventClient
│  │     ├─ state.rs          # SQLite schema、迁移、仓储方法
│  │     ├─ models.rs         # 模型端点管理（ModelManager）
│  │     ├─ provider.rs       # OpenAI 兼容请求 / 流式解析
│  │     ├─ context.rs        # 上下文装配与裁剪、会话命名
│  │     ├─ tools/            # 内置工具：mod / fs / exec / env / auth / mcp
│  │     ├─ permission.rs     # 授权门控、待决请求、会话级记忆
│  │     ├─ mcp/              # MCP client：registry / transport / convert / schema / config
│  │     ├─ tool_profile.rs   # 端点级工具调用契约档位
│  │     ├─ audit.rs          # 结构化审计事件与 hash 工具
│  │     ├─ config.rs         # apiarist.toml 读取
│  │     └─ paths.rs          # 数据目录 / 库 / endpoint / 日志路径
│  ├─ apiarist-cli/               # 运维 CLI（bin `apiarist`）
│  │  └─ src/main.rs          # clap 命令树 + 终端授权交互
│  └─ apiarist-view/              # L3 原生视图（bin `apiarist-view`）
│     └─ src/
│        ├─ main.rs           # 视图实体、渲染、会话视图、入口
│        ├─ shell.rs          # 标题栏 / rail / 占位页 / 布局常量 / 无头 UI 测试
│        ├─ permission_panel.rs # 窗口级授权面板
│        └─ view_state.rs     # view-state.json：tabs / 窗口几何
├─ docs/                      # 需求、ADR、研究、设计（本目录）
├─ scripts/                   # 构建与验收脚本
└─ reference/                 # 只读上游参考快照（被 gitignore）
```

---

## 2. crate 依赖

```mermaid
flowchart LR
    CLI["apiarist-cli<br/>bin: apiarist"] --> CORE["apiarist-core"]
    VIEW["apiarist-view<br/>bin: apiarist-view"] --> CORE
    VIEW --> KIT["gpui-kit 0.9.0"]
    KIT --> GPUI["gpui-pre 0.3.11"]

    CORE --> AXUM["axum 0.8 (ws)"]
    CORE --> TUNG["tokio-tungstenite 0.24"]
    CORE --> SQL["rusqlite (bundled)"]
    CORE --> REQ["reqwest (rustls)"]
    CORE --> RMCP["rmcp 3.9 (client, stdio)"]
    CORE --> KEY["keyring 3"]
```

| crate | 依赖 apiarist-core | 运行形态 | 是否可复用内核 | 说明 |
|---|---|---|---|---|
| `apiarist-core` | — | 库 + 由 `apiarist serve` 驱动 | — | 唯一接触状态与权限的层 |
| `apiarist-cli` | 是 | 独立进程 | 复用同一 `Client` | 调试 / 应急；也是内核启动入口 |
| `apiarist-view` | 是 | 独立 GUI 进程 | 复用同一 `EventClient` | **不得**引入 apiarist-core 的 UI 类型（反向也不允许） |

**边界纪律**：

- GPUI 类型不进入 `apiarist-core`；内核只认 JSON（ADR 0005）。
- 视图与 CLI 共用 `apiarist_core::client`，禁止各自演化协议。
- `apiarist-core` 不依赖 `apiarist-view` / `apiarist-cli`；依赖方向单向。

---

## 3. apiarist-core 模块组成

> 行数为 2026-11-25 `wc -l` 读数，仅用于规模感知；以符号名为准。

| 模块 | 文件 / 行数 | 职责 | 关键类型与外部接口 | 状态 |
|---|---|---|---|---|
| 入口 | `server.rs` / 229 | 单实例、配置加载、MCP 连接、绑定、停机 | `run() -> Result<()>`；`EndpointInfo { port, token, pid }`；`read_endpoint_info` / `write_endpoint_info` / `probe_port` | `FACT` |
| 协议分发 | `endpoint.rs` / 1344 | 握手、方法分发、prompt 轮次、工具循环、命令 | `ws_handler`；`dispatch`；`App`；`AppConfig`；`RunHandle`；`SessionOverride`；`MAX_TOOL_ROUNDS = 8` | `FACT` |
| 客户端 | `client.rs` / 675 | 拉起内核、单请求客户端、事件客户端 | `ensure_kernel()`；`KernelGuard`；`Client::{connect, call, call_with}`；`EventClient::{spawn, call}`；`KernelEvent::{Ready, Notification, Disconnected}` | `FACT` |
| 状态库 | `state.rs` / 1209 | schema v5、迁移、会话/消息/端点/治理表仓储 | `Store::open`；`create_session` / `list_sessions` / `get_session` / `delete_session`；`add_message_full`；端点 CRUD；`append_audit_event` | `FACT` |
| 模型管理 | `models.rs` / 181 | 端点 CRUD、默认端点、会话绑定、在线校验 | `ModelManager::{list, get, upsert, set_models, api_key, set_default, delete, use_for_session, check}`；`CheckReport` | `FACT` |
| 模型调用 | `provider.rs` / 538 | OpenAI 兼容请求体、流式增量解析、模型清单 | `ChatMessage` / `ToolCall` / `FunctionCall` / `ChatRequest` / `Delta`；`list_models`；`stream_chat` | `FACT` |
| 上下文 | `context.rs` / 151 | 按配对块裁剪、system prompt、会话命名 | `build_messages(...)`；`derive_session_name(first_user_text)`；`DEFAULT_SYSTEM_PROMPT` | `FACT` |
| 工具 | `tools/mod.rs` / 196 | 工具定义、调度、会话沙箱描述 | `definitions() -> Vec<Value>`；`execute(...)`；`ToolEnv`；`Sandbox`；`ToolOutcome` | `FACT` |
| 工具·文件 | `tools/fs.rs` / 476 | 读/写/列目录/覆盖快照 | 由 `execute` 分派；路径门控 + 审计 | `FACT` |
| 工具·脚本 | `tools/exec.rs` / 162 | 跨平台 shell 执行 | Linux `bash -lc` / Windows PowerShell；`APIARIST_SHELL` 覆盖 | `FACT` |
| 工具·环境 | `tools/env.rs` / 51 | 环境变量读取 | 只读、按类别授权 | `FACT` |
| 工具·授权辅助 | `tools/auth.rs` / 76 | 统一走 `Broker::ask` 的辅助 | `Need` 构造与审批 | `FACT` |
| 工具·MCP 桥 | `tools/mcp.rs` / 70 | 把 MCP 工具接入统一分派 | 调用 `McpRegistry` | `FACT` |
| 授权 | `permission.rs` / 384 | 判定、待决表、会话级记忆、超时/取消 | `Broker::{covers, remembered, revoke_mcp, revoke_session, reply, ask}`；`Need` / `Decision` / `Approval` / `AskResult`；`PermissionRequest`；`covers_path` | `FACT` |
| MCP 注册表 | `mcp/registry.rs` / 503 | 连接、发现、工具注入、调用、重载、停机 | `McpRegistry::{new, connect_all, definitions, lookup, status_json, call, reload, enable, shutdown}`；`McpToolRef` | `FACT` |
| MCP 传输 | `mcp/transport.rs` / 62 | stdio 子进程与生命周期 | `lifecycle`；`child_process` | `FACT` |
| MCP 转换 | `mcp/convert.rs` / 77 | 结果文本化 / 错误文本 | `to_outcome`；`error_text` | `FACT` |
| MCP schema | `mcp/schema.rs` / 174 | 工具 schema 归一化、名称校验 | `normalize`；`valid_tool_name` | `FACT` |
| MCP 配置 | `mcp/config.rs` / 107 | `[[mcp]]` 配置、白名单、超时、env | `McpServerConfig`；`validate` / `timeout` / `resolved_env` / `is_tool_allowed` | `FACT` |
| 档位 | `tool_profile.rs` / 259 | 端点级工具调用契约 | `ToolCallProfile`；`from_config` / `label` / `preserves_reasoning` / `default_effort` / `normalize_effort` / `min_max_tokens` / `shape_messages`；`detect` | `FACT` |
| 审计 | `audit.rs` / 148 | 事件结构、写入、hash | `AuditEvent`；`insert` / `record`；`sha256_hex` / `command_digest` / `exec_detail` / `args_hash` | `FACT` |
| 配置 | `config.rs` / 100 | `apiarist.toml` 候选路径与解析 | `ApiaristConfig` / `ProviderConfig`；`config_candidates`；`load` | `FACT` |
| 路径 | `paths.rs` / 50 | 数据目录口径 | `data_dir` / `db_path` / `endpoint_path` / `log_dir` / `ensure_data_dir` | `FACT` |

### 3.1 `endpoint.rs` 内部分层

```text
handle_socket
  ├─ 握手闸门（initialize + token）
  ├─ session/prompt、session/new → tokio::spawn（长任务）
  └─ dispatch（其余方法）
        ├─ 会话族：session/list|load|close|delete|cancel
        ├─ 配置族：set_config_option、session/profile、_apiarist/model/*
        ├─ 工作区族：_apiarist/session/rename|workspace
        ├─ MCP 族：_apiarist/mcp/list|reload|enable
        └─ 授权族：permission/reply

run_prompt
  ├─ 内置命令拦截（/new /workspace /clear /compact /model /temperature /effort /mcp /help）
  ├─ 落库 user 消息
  ├─ loop（≤ MAX_TOOL_ROUNDS）
  │    ├─ provider::stream_chat → session/update 增量
  │    ├─ 汇总 tool_calls → 落库 assistant
  │    ├─ tools::execute → permission::Broker::ask → 落库 tool
  │    └─ 重新装配上下文
  └─ 落库最终 assistant + 返回统计
```

---

## 4. apiarist-view 模块组成

| 文件 | 行数 | 职责 | 关键符号 |
|---|---|---|---|
| `main.rs` | 2885 | 视图实体、状态、渲染、会话页、入口 | `ApiaristView`、`SessionItem`、`MessageItem`、`EndpointLite`、`SessionFilter` / `SessionPhase`、`SelectionProbe`、`Render for ApiaristView`、`render_sessions`、`render_inspector`、`parse_*`、`main` |
| `shell.rs` | 632 | 外壳与布局 | `View`、`GROUPS`、`ALL`、`rail`、`titlebar`、`placeholder`、`inspector_visible_at`、`short_id`、`ui_tests` |
| `permission_panel.rs` | 207 | 窗口级授权面板 | `PermissionItem`、`upsert_permission`、`drop_permission`、`render` |
| `view_state.rs` | 315 | UI 元数据持久化 | `ViewState`、`WindowRect`、`load` / `save`、`prune_tabs` / `resolve_active` / `sanitize_window` |

### 4.1 `main.rs` 内部区块

| 区块 | 主要符号 | 说明 |
|---|---|---|
| 配色与常量 | `BG` / `PANEL` / `BORDER` / `TEXT` / `MUTED` / `ACCENT` / `USER_BUBBLE` / `BOT_BUBBLE` / `DANGER` / `OK` / `WARN` | 视觉简化优先 |
| 数据模型 | `SessionItem`、`MessageItem`、`EndpointLite`、`SessionFilter`、`SessionPhase` | 视图快照类型，不是内核模型 |
| 档位常量 | `EFFORTS`、`TEMPS` | 发送值与显示名 |
| 选区探针 | `SelectionState`、`SelectionProbe` | paint 阶段读取精确投影，避免 render 读 fallback |
| 视图实体 | `ApiaristView` | 连接、会话、消息、输入、授权、tab、状态、草稿 |
| 视图切换 | `set_view`、`inspector_visible` | rail 切换；窄屏收起检查器 |
| 视图态 | `persist_view_state`、`touch_tab` | `view-state.json` 读写 |
| 会话操作 | `refresh_sessions`、`create_session`、`delete_session`、`select_session`、`activate_session`、`load_messages` | 内核为权威；草稿仅内存 |
| 授权与工具 | `on_tool_update`、`reply_permission`（见权限面板回调） | 只提交输入事件 |
| 模型配置 | `refresh_endpoints`、`refresh_profile`、`cycle_effort`、`cycle_temp`、`push_config` | 底部配置栏 |
| 发送 | `do_send`、`send_now`、`cancel_run`、`note_gen_progress` | 流式、插话、取消 |
| 渲染 | `Render::render`、`render_sessions`、`render_inspector` | 三栏布局；无业务写 |
| 解析与工具函数 | `parse_sessions`、`parse_messages`、`parse_endpoints`、`safe_text`、`clip`、`tail`、`dot_color`、`field_row` | 净化不可信文本 |
| 入口 | `main` | 拉起内核、读视图态、开窗、注册调试检查器 |
| 测试 | `session_view_tests` | 筛选/分组/搜索纯函数 |

### 4.2 组件树（会话视图）

```text
Root
└─ 纵向
   ├─ shell::titlebar（品牌 / 内核胶囊 / 项目占位 / 状态 / 提示）
   ├─ permission_panel::render（窗口级，零高度时空层）
   └─ 横向
      ├─ shell::rail（工作 / 治理 / 能力 + 设置 + 内核点）
      └─ render_sessions
         ├─ 会话列（292px）
         │  ├─ 新建会话按钮
         │  ├─ 搜索框 search_state
         │  ├─ 筛选 chips（全部/待确认/进行中/空闲）
         │  ├─ 分组列表（阶段标题 + 会话行 + 删除 ×）
         │  └─ 底部计数
         ├─ 主区
         │  ├─ 会话头部（标题 / 模型 / 状态 / 删除）
         │  ├─ 消息滚动区（思考折叠 / 消息气泡 / 复制 / 工具预览）
         │  ├─ 选区提示条
         │  └─ 输入区（模型/档位/温度 chips + Input + 发送/停止）
         ├─ 检查器（328px，≥1100px 才显示；只读元信息）
         └─ SelectionProbe（必须在消息区之后）
```

---

## 5. apiarist-cli 组成

| 命令 | 子命令 / 参数 | 作用 | 关键实现 |
|---|---|---|---|
| `apiarist serve` | — | 前台启动内核 | `server::run` |
| `apiarist session` | `new [--dir]` / `list` / `workspace <id> [dir]` / `show <id>` / `close <id>` / `delete <id>` / `cancel <id>` / `rename <id> <name>` | 会话管理 | `session_cmd` |
| `apiarist chat` | `[--session <id>] <text>` | 单轮流式对话；工具触发时终端确认 | `chat`、`print_tool_progress`、`terminal_permission_reply` |
| `apiarist model` | `add <id> --base-url ... [--api-key] [--model ...] [--default]` / `list` / `check <id>` / `default <id>` / `use --session <id> <endpoint> <model>` | 端点管理 | `model_cmd` |
| `apiarist mcp` | `list` / `reload [name]` / `enable <name> [--disable]` | MCP 运维 | `mcp_cmd` |

CLI 定位：**调试与应急入口**，不是第二套产品界面。它复用 `apiarist_core::client::Client`，与视图共享同一协议。

---

## 6. 类型与数据边界

| 边界 | 允许 | 禁止 | 强制手段 |
|---|---|---|---|
| 内核 ↔ 视图 | JSON-RPC 帧（`Value`） | GPUI 类型、视图实体 | `apiarist-core` 不依赖 gpui |
| 内核 ↔ 模型 | OpenAI 兼容 JSON | 视图直连、视图持 key | 出站只在 `provider` |
| 视图 ↔ 文件 | 仅展示内核返回的摘要 | 视图自行拼绝对路径读写 | 协议只回展示字段 |
| 内核 ↔ 工具 | `ToolEnv` + `Sandbox` | 工具自建状态库 / 平行权限 | 统一 `execute` + `Broker` |
| 视图 ↔ 持久化 | `view-state.json`（UI 元数据） | 业务表、会话内容 | 视图无 SQLite 依赖 |
| 模块 ↔ 审计 | `AuditEvent` + `Store::append_audit_event` | 直接 UPDATE/DELETE 审计 | SQLite 触发器 |

---

## 7. 扩展点（How-to）

### 7.1 新增一个 RPC 方法

1. `endpoint::dispatch` 增加 `match` 分支（长任务需在 `handle_socket` 里单独 spawn）。
2. 入参从 `params` 取值并做**存在性 + 类型**校验；错误用 `error_frame(id, msg)`。
3. 涉及写操作时：先授权 / 写意图 → 事务提交 → 审计。
4. 在 `03-protocol-api.md` 增加方法表（入参/出参/错误/幂等/权限）。
5. CLI / 视图按需接；协议不向后兼容时同步改两侧。

### 7.2 新增一个内置工具

1. `tools::definitions()` 增加 OpenAI function schema。
2. `tools::execute` 增加分派；执行体放 `tools/<name>.rs`。
3. 在 `permission::Need` 中定义授权类别与 scope 粒度；走 `Broker::ask`。
4. 需要审计的副作用写 `AuditEvent`（覆盖写先快照）。
5. 更新 `07-tools-and-mcp.md` 的接口表与限制。

### 7.3 新增一个一级视图

1. `shell::View` 增加枚举项，并补齐 `label` / `glyph` / `key`。
2. `shell::GROUPS` 或底部区加入入口；`ALL` 同步。
3. `Render::render` 分支：`Sessions` 走 `render_sessions`，其余走 `placeholder` 或新页面。
4. 页面根节点加 `id` + `debug_selector`，便于无头测试。
5. `shell::ui_tests` 增加 `rail-<key>` 点击与 `view-<key>` 断言。

### 7.4 新增一张表 / 一次迁移

1. 提升 `state::SCHEMA_VERSION`，新增 `MIGRATION_Vn` 常量。
2. 在 `init_schema` 注册迁移，写入 `schema_migrations` 台账（version / applied_at / checksum）。
3. 迁移前 `VACUUM INTO` 备份；失败不触碰既有备份。
4. 同步 `05-data-model-storage.md`：字段、类型、约束、索引、回滚策略。

### 7.5 接入一个 MCP server

无需改代码：在 `apiarist.toml` 增加 `[[mcp]]` 块（name / command / args / env / cwd / available_tools / timeout / protocol_version），重启或 `_apiarist/mcp/reload`。运行时启用/停用用 `_apiarist/mcp/enable`，不写回配置。

---

## 8. 测试与调试资产

| 类型 | 位置 | 运行方式 | 覆盖 |
|---|---|---|---|
| 内核单测 | `apiarist-core` 各模块 `#[cfg(test)]` | `cargo test -p apiarist-core` | 状态库迁移/治理表、授权、审计、工具、MCP schema 等 |
| 视图单测 | `shell::tests`、`session_view_tests`、`view_state::tests`、`permission_panel::tests` | `cargo test -p apiarist-view` | 分组顺序、筛选、搜索、布局断点、视图态校验、权限去重 |
| 无头 UI 测试 | `shell::ui_tests` | 同上（`#[gpui::test]`） | 真实渲染 rail / 占位页，按 `debug_selector` 点击并断言 |
| 协议 / 实机证据 | `docs/research/probes/` | 按各 README | 端到端、IME、流式、MCP、生命周期 |
| 调试检查器 | `apiarist-view` debug 构建 | `Ctrl+Alt+I` | GPUI 元素检查器 |
| 启动视图选择 | 环境变量 `APIARIST_VIEW_START=<key>` | 启动时 | 确定性截图 / 定位页面 |
| 数据目录隔离 | 环境变量 `APIARIST_DATA_DIR` | 启动时 | 测试不污染真实数据 |

构建 / 测试命令（本机镜像）：

```bash
~/.cargo/bin/cargo test -p apiarist-view \
  --config 'source.crates-io.replace-with="rsproxy-sparse"' \
  --config 'source.rsproxy-sparse.registry="sparse+https://rsproxy.cn/index/"'
```

> `gpui-kit/test-support` 会把 `gpui-fast` 拉进解析并与 `taffy` 版本冲突；视图无头测试因此直接依赖 `gpui-pre` 的 `test-support`（`apiarist-view/Cargo.toml` 有注释说明）。

---

## 9. 规模与复杂度

| 文件 | 行数 | 复杂度信号 | 建议 |
|---|---:|---|---|
| `apiarist-core/src/endpoint.rs` | 1344 | 方法分发 + 轮次 + 工具循环集中 | 后续按「会话族 / 模型族 / MCP 族」拆模块，先补协议测试再拆 |
| `apiarist-core/src/state.rs` | 1209 | schema + 仓储 + 迁移 | 迁移与仓储可分文件；事务边界需在 05 固定 |
| `apiarist-core/src/client.rs` | 675 | 拉起内核 + 同步客户端 + 事件客户端 | 保持对视图/CLI 的单一入口 |
| `apiarist-view/src/main.rs` | 2885 | 视图实体 + 消息渲染 + 入口 | 渲染区块可按「会话列 / 消息区 / 输入区 / 检查器」拆组件 |
| `apiarist-core/src/provider.rs` | 538 | 流式 SSE 解析 + 档位整形 | 档位逻辑已在 `tool_profile`，避免回流 |
| `apiarist-core/src/mcp/registry.rs` | 503 | 子进程生命周期 + 工具表 | 重载/停机路径优先补测试 |
| `apiarist-core/src/tools/fs.rs` | 476 | 路径门控 + 快照 + 审计 | 安全关键，改动必须带单测 |

---

## 10. 已实现 / 未实现清单（代码视角）

| 代码域 | 状态 | 说明 |
|---|---|---|
| `server` / `endpoint` / `client` | `FACT` | 协议主链路完整 |
| `state` schema v5 + 迁移 + 审计触发器 | `FACT` | 治理表已建；业务逻辑未接 |
| `permission` | `FACT` | 进程内记忆；`permission_grants` 表尚未作为持久层使用 |
| `tools` / `mcp` | `FACT` | 六工具 + MCP；隔离为约定级 |
| `provider` / `tool_profile` | `FACT` | 通用档零回归；特殊档按端点隔离 |
| `apiarist-view` 外壳 + 会话视图 | `FACT` | 其余一级视图为占位页 |
| 托盘（L2） | `TARGET` | 无 crate |
| 资产治理 / 项目 / 行业 / 知识 / 编排 / 治理页面 | `TARGET` | 需求已定，代码未实现 |

---

## 11. 关联

- 上一册：[01-architecture-overview.md](01-architecture-overview.md)
- 协议展开：`03-protocol-api.md`（B2）
- 数据展开：`05-data-model-storage.md`（B3）
- 视图展开：`08-view-architecture.md`（B4）
- 需求与验收：[apiarist-requirements.md](../../requirements/apiarist-requirements.md)
