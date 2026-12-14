# 03 · 核心功能与「后续不再需要」清单

日期：2026-11-09 · 状态：**分析文档**（代理产出）。三档判定均给出源码事实与**已裁定依据**；**不新增任何 `USER` 裁定**，凡涉及产品取舍之处均标注为「待裁定」。
关联：[INDEX.md](INDEX.md) · [01-module-annotations.md](01-module-annotations.md) · [02-business-flows.md](02-business-flows.md) · [product.md](../../product.md) · [architecture.md](../../architecture.md)

---

## 1. 判定方法

三档定义：

| 档 | 含义 | 处置动作 |
|---|---|---|
| **A 核心必读** | apiarist 内核要做等价能力，必须读懂其实现思路 | 精读，产出设计输入 |
| **B 借鉴但重写** | 机制值得参考，但实现要按 apiarist 边界重写 | 读思路，不抄代码 |
| **C 后续不再需要** | 与 apiarist 已裁定边界冲突，或对 apiarist 无增量 | 直接跳过，不再进入上下文 |

**判定依据来源**（全部是本仓库已存在的裁定，不是本文新增）：

| 依据 | 内容 | 出处 |
|---|---|---|
| U4 | 仅调用远端模型，本机不部署推理 | [product.md](../../product.md) |
| U7 | goose 仅作只读源码参考，不建立 fork、不整棵复用；内核与视图自研 | [product.md](../../product.md) |
| U8 | 做原生 GUI，不做浏览器；目标仅 Windows，不考虑 WSL2 | [product.md](../../product.md) |
| U9 / U13 | 启用 OS 级沙箱；但主要设计预算在会话资产而非隔离强度 | [product.md](../../product.md) |
| U10 / U11 / U12 | 默认写入收敛到会话目录；跨会话禁写 + 并行冲突仲裁；资产膨胀/冲突/误删/不透明由平台侧解决 | [product.md](../../product.md) |
| U14 | L3 视图采用 GPUI + GPUI Kit | [product.md](../../product.md) |
| ADR 0003 D1–D6 | 只读参考、不 fork、不做浏览器、仅 Windows、启用 OS 沙箱 | [ADR 0003](../../decisions/0003-native-gui-and-reference-only.md) |
| ADR 0004 D1–D4 | 写面收敛 / 跨会话禁写与仲裁 / 冷归档默认全留 / 平台侧强制治理 | [ADR 0004](../../decisions/0004-session-workspace-and-asset-governance.md) |
| ADR 0005 | 视图框架改判 GPUI + GPUI Kit | [ADR 0005](../../decisions/0005-ui-framework-gpui-kit.md) |

> **口径提醒**：本文的「A/B/C」是**阅读优先级**判定，不是「goose 代码质量」评价，也不改变 [goose-capability-analysis.md](../goose-capability-analysis.md) 的任何结论。

---

## 2. A 档 · 核心必读

### A1. 读法与目标

| 序号 | 目标文件 | 行数量级 | 为什么必读 | 读完要产出的东西 |
|---|---|---|---|---|
| A1-1 | `crates/goose-agent/src/machine.rs` | 325 | 状态机本体（`step` / `run` / `apply` / `finalize`）——apiarist 内核循环的参考骨架 | apiarist 内核循环的步骤模型与取消语义 |
| A1-2 | `crates/goose-agent/src/operation.rs` | 222 | 算子接口、状态枚举、轮次终止判定 | apiarist 算子协议定义 |
| A1-3 | `crates/goose-agent/src/inference.rs` | 627 | 推理步骤：可见性投影、合并、空响应重试 | apiarist 上下文装配与推理重试策略 |
| A1-4 | `crates/goose/src/agents/services.rs` | 1,400+ | 内核门面：轮次互斥、用户消息先落库、确认重入 | apiarist 会话调度器的骨架 |
| A1-5 | `crates/goose/src/agents/state_machine/session.rs` | 386 | effect 落库顺序（先持久化后 emit） | apiarist 事件与持久化的一致性顺序 |
| A1-6 | `crates/goose/src/session/session_manager.rs` | 5,836 | 唯一状态库：schema、迁移、事务、用量 | apiarist 内核数据契约的**唯一强参考** |
| A1-7 | `crates/goose/src/agents/state_machine/ops_toolcalling.rs` | 991 | 工具执行算子全流程 | apiarist 工具执行与审批的落点 |
| A1-8 | `crates/goose/src/permission/permission_inspector.rs` | 246+ | 模式判定与 fail-closed 边界 | apiarist 权限判定的**反面教材 + 正面结构** |
| A1-9 | `crates/goose/src/agents/extension_manager/lease.rs` | ~880 | 工具解析、可见性、畸形名恢复 | apiarist 工具目录与路由设计 |
| A1-10 | `crates/goose-provider-types/src/base.rs`（`Provider` trait 段） | 532–650 | provider 抽象契约 | apiarist 模型出站抽象的最小接口 |
| A1-11 | `crates/goose/src/acp/server.rs`（`on_prompt` / `forward_agent_stream` / 权限段） | 3,859 | ACP server 的请求→事件→通知主链 | apiarist ACP 单通道实现骨架 |
| A1-12 | `crates/goose/src/acp/server/dispatch.rs` + `crates/goose-acp-macros/src/lib.rs` | 511 + 319 | 类型化分发与自定义方法机制 | apiarist 领域端点分发的机制参考 |
| A1-13 | `crates/goose/src/context_mgmt/mod.rs` | 464 | 压缩触发、可见性软隐藏、落库 | apiarist 上下文预算（C 轴）实现参考 |
| A1-14 | `crates/goose/src/agents/platform_extensions/developer/` | ~1,500 | **写文件与 shell 的默认实现位置** | apiarist 写面收敛要改造的**具体起点** |

### A2. 为什么是这 14 处

- **A1-1 ~ A1-5**：构成「一轮对话」的完整骨架（[02-business-flows.md](02-business-flows.md) 流程 C）。apiarist 内核是自研 Rust 进程，这套「有序可重入管线 + 每步可取消 + 效果先落库再 emit」的组合是唯一被上游大规模验证过的结构。
- **A1-6**：apiarist 的「内核是唯一有状态方」（[architecture.md](../../architecture.md) 第 3 节）需要一个等价的状态库。goose 的 SQLite 方案（单文件、WAL、每条消息一事务、版本号迁移）是**可回读的最接近物**；但它**没有**资产表、没有写审计（见第 5 节），apiarist 必须在其上自研扩展。
- **A1-7 ~ A1-9**：工具链是 apiarist 与上游差异最大的地方（上游是「检测 + 审批」，apiarist 要「写面收敛 + 平台侧强制」），因此上游这一段**必须读**——读它是为了知道**要改哪里**，不是为了抄。
- **A1-10 ~ A1-12**：协议面。apiarist 已裁定 ACP 单通道（[architecture.md](../../architecture.md) 第 2 节），上游的分发与事件构造可直接对照；但 apiarist **自研**领域端点分发，不依赖 `#[custom_method]` 宏。
- **A1-13**：上下文预算（C 轴）是 apiarist 明确要保留的能力。
- **A1-14**：上游默认允许写文件与跑 shell；apiarist 的 U10/U11 要在此处改起。**不读这处就无法判断改造量。**

### A3. A 档的阅读产出要求（建议）

读完 A 档应能回答：

1. apiarist 内核循环的步骤模型是什么（哪些是状态、哪些是纯函数）？
2. 「先持久化后 emit」的顺序如何在 apiarist 的单一状态库里落地？
3. 工具执行在哪一层插入审批，写面收敛在哪一层插入路径校验？
4. 用户可见性与模型可见性是否需要像 goose 那样分开（`user_visible` / `agent_visible`）？
5. 状态库的 schema 版本迁移策略如何避免升级期数据损坏？

---

## 3. B 档 · 借鉴但重写

| 编号 | 对象 | 位置 | 可借鉴什么 | 必须改什么 | 依据 |
|---|---|---|---|---|---|
| B1 | Provider 抽象 | `crates/goose-provider-types/src/base.rs:532-650` | `stream` 为主方法、`complete` 用默认实现派生（`:553-562`）、上下文上限解析（`:569`）、重试策略（`:575`） | apiarist 只需少数远端厂商；需自带模型目录与配额 | U4 |
| B2 | provider HTTP 客户端 | `crates/goose-providers/src/api_client.rs:25`、`:252`、`:322` | TLS/超时/默认头/查询参数的统一封装 | apiarist 需**出站经 L1 受控代理**（[security.md](../../security.md) 第 7 节），不能直连 | [security.md](../../security.md) |
| B3 | 配置分层与密钥保护 | `crates/goose/src/config/base.rs:203-207`、`:639-676`；`providers/private_file.rs:90`、`:240-257` | 分层配置优先级（`:774-778`）、原子写（临时文件 + `rename`）、Windows 受保护 DACL | apiarist 是单用户本机，层级可简化；密钥策略由 apiarist 定 | U9 |
| B4 | 用量账本 | `crates/goose/src/session/session_manager.rs:2671-2759` | 「逐次明细 + 累计差额」双写（`:2682-2717` 补 `carried_forward`、`:2719-2753` 更新累计） | apiarist 需把 token/成本与**会话资产**分开核算 | [architecture.md](../../architecture.md) 第 4 节 |
| B5 | hooks 事件模型 | `crates/goose/src/hooks/mod.rs:54-67`（12 类事件） | 事件分类与「阻塞型钩子」概念（`pre_tool_hook.rs:29-54`、`stop_hook.rs:67-72`） | apiarist 事件面应与**领域端点**对齐，不照搬 12 类 | [architecture.md](../../architecture.md) 第 5 节 |
| B6 | 上下文可见性双轨 | `crates/goose-provider-types/src/conversation/message.rs:829-860` | `user_visible` / `agent_visible` / `compaction_summary` 三个标记位（`:831`、`:833`、`:850`） | apiarist 需要把「模型可见」与「用户可见」与**资产可见性**再拆一层 | U12 |
| B7 | 压缩摘要落库方式 | `crates/goose/src/session/session_manager.rs:2312-2366` | 只改 `metadata` 不动正文（`:2337-2344`） | 同上 | U12 |
| B8 | token 计数与预算 | `crates/goose/src/token_counter.rs:10`、`:56-76`；`context_mgmt/mod.rs:30-53` | 预算阈值可配置、可见消息累加、缓存 | apiarist 的 C 轴预算尚为 `OPEN` | [product.md](../../product.md) 第 2 节 |
| B9 | 错误回传给模型继续 | `crates/goose/src/agents/reply_parts.rs:319-327` | 把 provider 错误包装成流内错误，让循环能继续并把错误喂回模型 | apiarist 需保留该机制 | — |
| B10 | 有界交接备忘录 | `crates/goose/src/acp/handoff.rs:36`、`:54` | 跨 agent 交接时的 token 预算约束 | apiarist 若做多 agent 并行（U5）需要类似上限 | U5 |
| B11 | 工具名规范化与畸形恢复 | `crates/goose/src/agents/extension_manager/mod.rs:362-364`、`:539-555` | 前缀命名 + 模型写错分隔符的修复 | apiarist 工具目录同样会遇到 | — |
| B12 | 工具 schema 归一 | `crates/goose/src/agents/tool_schema_normalize.rs:5-` | 折叠 `oneOf/anyOf` 提升兼容性 | 按 apiarist 目标厂商取 | — |
| B13 | 有界交接 / 取消令牌模式 | `crates/goose-agent/src/machine.rs:161-192`、`:250-285` | 取消令牌贯穿 + 收尾补错误响应 | apiarist L3 关闭/取消语义需照此设计 | [architecture.md](../../architecture.md) 第 7 节 |
| B14 | 声明式 provider | `crates/goose/src/config/declarative_providers.rs:414` | 用配置注册 provider | apiarist 需自带模型目录（见 B15） | — |
| B15 | canonical 模型注册表 | `crates/goose-provider-types/src/canonical/`（`catalog.rs` 19 KB、`registry.rs` 7.6 KB） | 「厂商模型 → 规范模型」映射思想 | apiarist 只接远端但需要模型能力表（上下文上限、是否支持工具） | U4 |

---

## 4. C 档 · 后续不再需要

### 4.1 目录级清单

| # | 路径 | 规模 | 事实理由 | 对应裁定 |
|---|---|---|---|---|
| C1 | `ui/`（全部） | 658 文件 / 10.7 MB | 纯 Node 工程，全树无 `Cargo.toml`（非 Cargo workspace 成员）；`ui/desktop/package.json:151` electron 43.4.0、`:90` react 19.2.8；`ui/package.json:3-8` 定义 npm workspaces | U8「不做浏览器视图、WebView、Electron/Tauri/Wails 桌面壳」 |
| C2 | `documentation/`（全部） | 864 文件 / 317.7 MB（占快照 89.3%） | 非 workspace 成员（`Cargo.toml:2-4` 仅 `crates/*`）；Docusaurus 站点（`documentation/package.json:20`）；306 个 md/mdx + 306.3 MB 媒体 | U7「不 fork 整棵上游」、非目标「上游文档站」 |
| C3 | `crates/goose-local-inference/` | 25 文件 / 370 KB | llama.cpp / MLX / Whisper 本地推理；被 `goose-providers/Cargo.toml:40`（optional）间接引入 | U4「仅调用远端模型，本机不部署推理」 |
| C4 | `crates/goose/src/dictation/` | 6 文件 / 2.8 MB | 本地 Whisper 听写（`goose/Cargo.toml:203-210` 归在 local-inference 下） | U4 |
| C5 | `crates/goose/src/live_voice/` + `crates/goose-providers/src/openai_live*.rs` + `live*.rs` | 7 文件 / 93 KB + ~68 KB | 实时语音会话（feature `live-voice`） | U4（推理全在远端时语音属独立能力域）+ 非目标「不把 MCP 跨宿主通用性当主目标」 |
| C6 | `crates/goose-roaming/` + `roaming` feature | 17 文件 / 123 KB | iroh P2P 漫游（`crates/goose-roaming/Cargo.toml:9`、`:16-17`）；`goose-cli/Cargo.toml:113`；**既不在 default 也不在 portable-default** | 非目标「公网部署、多用户」 |
| C7 | `crates/goose/src/gateway/` | 5 文件 / 156 KB | Telegram 聊天平台接入 + 配对（`gateway/mod.rs:95-100`，仅 `"telegram"` `:97`） | 非目标「公网服务、多用户与账号体系」 |
| C8 | `crates/goose/src/posthog.rs` + `otel/` + `tracing/` | 604 行 + 6 文件 | 遥测与可观测上报（`goose/Cargo.toml:14-22`、`lib.rs:34-39`） | 非目标「公网服务」；apiarist 为单用户本机 |
| C9 | `services/ask-ai-bot/` + `oidc-proxy/` | 29+8 文件 / 113 KB | Discord bot 与 Cloudflare Worker，均为独立 Node 服务 | 非目标「公网部署、多用户与账号体系」 |
| C10 | `crates/goose/src/recipe/` `scheduler/` `skills/` `plugins/` `hints/` `slash_commands/` `goose_apps/` `prompts/` | 18,461 行 | 模板 / cron / 技能 / 插件 / 提示文件 / 斜杠命令 / MCP App 元数据 | 非目标「软件开发生命周期治理、知识资格内核、技能路由」；U7 不整棵复用 |
| C11 | `crates/goose/src/session/export_html/` + `export_markdown.rs` + `session/import_formats/` | 3 文件 + 2.7 万行级 | 会话导出为 HTML/Markdown、导入 Claude Code/Codex/Pi 格式（`session/import_formats/mod.rs:7-9`） | 面向多端展示与跨工具迁移；apiarist 形态不涉及 |
| C12 | `crates/goose-sdk/` + `crates/goose-sdk-types/` | 34+7 文件 | GDK 与 uniffi 绑定（Python/Kotlin，`goose-sdk/Cargo.toml:11-13`）；`_goose/*` wire types | 非目标「公网服务、多用户与账号体系」；apiarist 自研端点契约 |
| C13 | `.github/` + 根治理材料（`AGENTS.md` `CLAUDE.md` `CONTRIBUTING.md` `GOVERNANCE.md` `CODE_OF_CONDUCT.md` `MAINTAINERS.md` `SECURITY.md` `MERGE_FIXES.md` `CUSTOM_DISTROS.md` `I18N.md`） | 51 文件 / ~48 KB | 上游贡献者治理流程与发布治理 | 非目标「上游贡献者治理材料及其指令文件」 |
| C14 | `buzz/` `scripts/` `evals/` `examples/` `workflow_recipes/` | 53 文件 / 498 KB | issue 自动化、构建评测脚本、示例 | 非目标「fork 整棵上游」 |
| C15 | `bin/`（Hermit）+ `flake.nix`/`flake.lock` + `Dockerfile` + `.dockerignore` + `BUILDING_DOCKER.md` + `BUILDING_LINUX.md` + `RISCV_SETUP.md` + `.devcontainer/` | 14 文件 | Hermit 启动器、Nix 构建、Docker、devcontainer、RISC-V 说明 | U8「不考虑 WSL2」+ 非目标「fork 整棵上游」 |
| C16 | `crates/goose-local-inference` 之外的多平台 target 适配 | — | `goose/Cargo.toml:249-264`（windows/apple/linux/unix 段）、`goose-cli/Cargo.toml:80-91`；`goose/src/recipe/read_recipe_file_content.rs:55`、`:104` | U8「目标仅当前 Windows，不以跨平台适配为当前目标」 |
| C17 | `crates/goose/src/providers/` 下的**厂商广度**（59+ 模块） | 35,418 行 | 36 个显式注册（`providers/init.rs:64-183`）+ 各厂商 OAuth / CLI 包装 / 清单刷新 | U4（apiarist 只接远端少数厂商）；**但 `Provider` trait 本身属 A/B 档** |
| C18 | `crates/goose/src/providers/toolshim.rs` | 82 KB | 给无原生工具调用能力的模型做文本兜底 + 解释器（含 `LocalInterpreter` `:881` 调本地 llama.cpp） | U4；apiarist 目标厂商均支持原生工具调用时不需要（**待裁定**：目标厂商清单） |
| C19 | `crates/goose/src/checks/` + `agents/state_machine/ops_doctor.rs` + `ops_review*` | 919 行 + — | review checks / doctor 环境诊断 | 面向「软件开发生命周期治理」 |
| C20 | `crates/goose-download-manager/` | 3 文件 / 27 KB | 模型/文件下载（`goose/Cargo.toml:164`） | U4（本机不部署模型） |

### 4.2 「跳过」不等于「不存在」——三条注意事项

1. **C1 之外的上游没有 Rust 原生 GUI 代码。** `crates/goose/src` 中与界面相关的只有 ACP 侧的消息分块与通知构造（`acp/server/message_meta.rs:88-105`、`acp/server/tool_calls/conversion.rs`），属**协议载荷构造**，不是渲染层。→ 上游 GUI 侧对 apiarist **零可借鉴价值**，apiarist L3 完全自研（U14 + ADR 0005）。
2. **C2 的 documentation 是上游最有价值的「说明性」部分，但不在源码参考范围内。** 它明确写过「权限回调不是沙箱」「工作目录不是边界」（见 [goose-capability-analysis.md](../goose-capability-analysis.md) 第 2.5 节所引行号）。本仓库已把这两句转写为**事实结论**，因此后续读源码时**不必再读 313 MB 文档站**。若需要逐条引用原文，`documentation/docs/gdk/**` 是唯一入口。
3. **C7/C8/C9 触及「公网」但不完全无关。** 单用户本机工作台若将来要接通知渠道（如系统通知），那是 **L2 托盘**的职责（[architecture.md](../../architecture.md) 第 1 节），与上游的 Telegram 网关不是同一层，**不可复用**。

### 4.3 仍然值得一读的「反例位点」

即使属于 C 档，这几处的**源码事实**值得记住，因为它们定义了 apiarist 的差异点：

| 位置 | 事实 | 意义 |
|---|---|---|
| `crates/goose/src/permission/permission_inspector.rs:161` | `Auto` 模式直接 `Allow` | 上游默认档短路审批；apiarist 不继承（[security.md](../../security.md)） |
| `crates/goose/src/session/session_manager.rs:2600-2636` | `delete_session` 是**硬删除**（四表同事务 DELETE） | apiarist 要求软删除 + 回收区（ADR 0004 D4） |
| `crates/goose/src/session/session_manager.rs:106`、`:243` | `archived_at` 只有手动归档标记，**无自动冷归档** | apiarist 要求会话结束迁冷归档、默认全留（ADR 0004 D3） |
| `crates/goose/src/agents/platform_extensions/developer/` | 默认扩展直接写文件、跑 shell，无路径收敛 | apiarist 的写面收敛在此改造（U10/U11） |
| `crates/goose/src/acp/transport/mod.rs:177-186` | `/health`、`/status` 无认证且 CORS 全开 | 上游远程服务端点；apiarist 只绑 loopback 且不做浏览器（U8） |

---

## 5. 上游**没有**、apiarist 必须自研的部分（价值空位）

以下是 apiarist 四个能力域在 goose 源码与文档中**均未找到**的实现。检索范围为 `crates/goose/src/**`、`crates/goose-context-management/src/**`，逐项检索结论如下（检索词与命中见括号）：

| apiarist 要求 | 检索结论 | 证据 |
|---|---|---|
| 会话专属工作目录（per-session workspace） | **未找到** | `Session.working_dir`（`session_manager.rs:79`）是用户项目路径，全局共享；DB 是单文件 `{data_dir}/sessions/sessions.db`（`:1116`）。检索词 `session_workspace / per_session / sandbox`；`sandbox` 命中均为 MCP App 的 CSP iframe 或测试临时目录 |
| 写路径收敛到会话目录 | **未找到** | 检索词 `write_scope / writable_paths / allowed_paths / write_guard`；仅 `skills/mod.rs:313` 的 `SkillDirectory.writable`（技能源 CRUD，非会话写路径）与 `sources.rs:35-39` `require_mutable_type` |
| 跨会话目录禁写 | **未找到** | 检索词 `cross_session / forbid_write / session isolation`；`add_message` 仅按 `session_id` 绑定（`:2218`、`:2246`），无跨会话校验与隔离锁 |
| 写意图登记 / 仲裁 | **未找到** | 检索词 `write_intent / intent_log / pending_write / write_approval / arbitrat`；唯一 `intent` 命中为 `session_naming.rs:232` 的提示文本 |
| 会话资产清单 | **未找到（会话级）** | 检索词 `asset / manifest / asset_manifest / asset_registry`；命中均为 `provider_inventory_*`（厂商模型清单，`providers/inventory/mod.rs:1220`、`:1237`）与测试夹具 |
| 软删除回收区 | **未找到** | 检索词 `soft_delete / deleted_at / trash / recycle`；`delete_session`（`:2600-2636`）为硬删除 |
| 会话结束冷归档 | **未找到（自动）** | 仅手动 `archived_at`（`:106`、列 `:1200`、唯一写入点 `acp/server/manage_sessions.rs:243`）；无自动触发、无移出热库 |
| 写操作审计 | **未找到** | 检索词 `audit / write_log`；`usage_ledger`（`:1232-1245`）只记 token 与成本 |
| 并行写冲突仲裁 | **未找到** | 无跨会话写锁、写队列或 CAS；并发保护只到「每条消息一个 SQLite 事务 + WAL」（`:1099`、`:2220`） |

**唯一正面事实**：goose 确实做到了「内核是唯一有状态方」——单一 SQLite 库承载会话、消息、用量（`session_manager.rs:1140-1293`），**这一层值得继承**；但「治理与仲裁层」在上游是空白，**只能自研**。

> 措辞纪律：这五类能力不是「goose 的缺陷」，而是**上游公开声明不做**（见 [goose-capability-analysis.md](../goose-capability-analysis.md) 第 4.4 节）。文档中应写「上游不做，apiarist 自研」，不写「补齐上游缺失」。

---

## 6. 最小参考集（若上下文预算受限）

若只允许读 **10 个文件**，建议如下（按阅读顺序）：

| 序 | 文件 | 读它得到的结论 |
|---|---|---|
| 1 | `crates/goose-agent/src/machine.rs` | 内核循环骨架 |
| 2 | `crates/goose/src/agents/services.rs` | 一轮对话的调度与持久化顺序 |
| 3 | `crates/goose/src/session/session_manager.rs`（只看 schema 与事务段） | 唯一状态库怎么建 |
| 4 | `crates/goose/src/agents/state_machine/ops_toolcalling.rs` | 工具执行与审批落点 |
| 5 | `crates/goose/src/permission/permission_inspector.rs` | 权限判定与默认档短路 |
| 6 | `crates/goose/src/acp/server.rs`（只看 `on_prompt` 与 `forward_agent_stream`） | ACP 主链 |
| 7 | `crates/goose-provider-types/src/base.rs`（只看 `Provider` trait） | 模型出站契约 |
| 8 | `crates/goose/src/context_mgmt/mod.rs` | 上下文预算 |
| 9 | `crates/goose/src/agents/platform_extensions/developer/` | 写面改造起点 |
| 10 | `crates/goose/src/acp/transport/mod.rs` | 上游远程服务边界（并据此确认 apiarist 不需要） |

**读完后可以完全跳过**：`documentation/`、`ui/`、`local-inference`、`dictation`、`live_voice`、`roaming`、`gateway`、`telemetry/otel`、`recipes/scheduler/skills/plugins/hints`、`providers/` 下的厂商广度、`sdk`。

---

## 7. 风险与误读提示

| 风险 | 表现 | 规避 |
|---|---|---|
| 按文件名找逻辑扑空 | 找 `Agent` / `Agent::new` / `tool_execution.rs` 里的执行逻辑 | 见 [01-module-annotations.md](01-module-annotations.md) 第 10 节 |
| 把注释当实现 | `agents/state_machine/mod.rs:5-6` 仍写 `Agent::reply` | 以符号引用为准，注释只作线索 |
| 把「上下文压缩」当「资产治理」 | goose 的 `agent_visible=false` 是**消息可见性** | 见本文第 5 节 |
| 把「审批机制齐全」当「有安全边界」 | 上游文档自述权限回调不是沙箱 | [goose-capability-analysis.md](../goose-capability-analysis.md) 第 2.5 节 |
| 把「有单库」当「有治理」 | 单库 ≠ 写入仲裁 ≠ 审计 | 本文第 5 节 |
| 误读 C 档为「已删除」 | C 档只是**阅读优先级**，源码仍在快照里 | — |
| 误读本文为裁定 | 本文是代理分析 | 判定依据均指向已有裁定；新取舍标「待裁定」 |

---

## 8. 仍 `UNKNOWN`

- apiarist 目标 provider 清单未定 → C17 的收敛范围未定。
- apiarist 是否需要 toolshim（取决于目标厂商是否原生支持工具调用）未定 → C18 归类可能反转。
- apiarist 内核数据契约（存储格式、事务边界、备份恢复、迁移路径）仍 `OPEN`（[product.md](../../product.md) 第 2 节）→ A1-6 只能作为**参考输入**，不是目标形态。
- OS 级沙箱具体机制未定 → A1-8 / A1-14 的改造方案依赖该裁定。
- apiarist 是否保留 Ratatui 应急入口未定 → 与上游 `ui/text` 无关，但影响 CLI 形态取舍。

---

## 9. 关联

[INDEX.md](INDEX.md) · [01-module-annotations.md](01-module-annotations.md) · [02-business-flows.md](02-business-flows.md) · [upstream.md](../upstream.md) · [goose-capability-analysis.md](../goose-capability-analysis.md) · [product.md](../../product.md) · [architecture.md](../../architecture.md) · [security.md](../../security.md) · [ADR 0003](../../decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](../../decisions/0004-session-workspace-and-asset-governance.md) · [ADR 0005](../../decisions/0005-ui-framework-gpui-kit.md)
