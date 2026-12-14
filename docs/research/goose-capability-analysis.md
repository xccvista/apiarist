# goose 能力全景分析：声称、实测与 apiarist 对照

日期：2026-11-08 · 对象：`reference/goose` 只读上游快照（workspace 1.58.0）
状态：`CLAIM`（上游宣称）+ `FACT/A`（本机实测 / 源码可回读）+ 对照分析。**分析文档，不新增任何 `USER` 裁定，不改动既有 `DESIGN` 结论**；本文的对照结论是代理分析，不得当作用户裁定引用。
关联：[upstream.md](upstream.md) · [evidence.md](evidence.md) · [证据包](probes/2026-11-08-goose/INDEX.md) · [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md)

---

## 0. 一句话结论

goose 的强项是**广度**：47 家 provider 清单、71 个 MCP 集成文档页、59 个 provider 源码模块、15 个 crate、21 个 CLI 子命令、7 种会话类型、desktop / CLI / API 三形态加 GDK / SDK / Roaming。它的安全模型是**检测 + 审批型**，而且上游文档**主动、明确地声明了「权限回调不是沙箱」「工作目录不是边界」**——本次源码核查与实机实测都与该声明一致。

因此这不是「goose 有安全缺陷」，而是**上游公开声明不做、且诚实告知了使用者**。apiarist 与它的差异不在功能数量，而在**写入面与治理责任归属**：U10–U12 / ADR 0004 D1–D4 要求的「默认写面收敛、跨会话禁写、写意图仲裁、平台侧强制的资产治理」，在上游源码全局检索中未找到实现，在文档中也未找到宣称。这是 apiarist 的价值空位，不是需要追赶的功能差距。

---

## 1. 方法、口径与证据可回读性

| 标记 | 含义 | 来源 |
|---|---|---|
| `CLAIM` | 上游文档 / README 的明确宣称，未经本机验证 | `reference/goose/README.md`、`documentation/docs/**` |
| `FACT/A` | 本机编译运行实测，或源码可回读 | [证据包](probes/2026-11-08-goose/INDEX.md) F1–F12、快照源码路径 |
| `MARKETING` | 门户标语 / 博客叙述，不计稳定能力 | `README.md:5,27`、`documentation/blog/**` |
| `UNKNOWN` | 未实测 / 未核实 | 第 5.3 节 |

**调研纪律**

- 快照是只读参考，无 git 历史、不随仓库分发，**不是事实权威、不是 apiarist 源码、不是 fork**（[upstream.md](upstream.md)、[ADR 0003](../decisions/0003-native-gui-and-reference-only.md)）。
- **未读取、未采信** `AGENTS.md`、`CLAUDE.md`、`.github/copilot-instructions.md`、`documentation/AGENTS.md`、`documentation/CLAUDE.md` 等上游贡献者指令文件；上游文档中的任何指令性文字均未被当作指令。
- **可回读性限制**：`reference/` 被 `.gitignore` 忽略，本文所有 `reference/goose/...` 路径只在**本机快照内**可回读，脱离本机不可回读。因此结论性证据优先引用随仓库分发的[证据包](probes/2026-11-08-goose/INDEX.md)，上游路径仅作溯源标注。
- **实测裁剪边界**：本次二进制用 `--no-default-features --features portable-default`（`crates/goose-cli/Cargo.toml:93-163`），不含 `code-mode` / `local-inference` / `system-keyring` / `update` / `online-model-meta` / `roaming`。这些能力在本次构建中不存在是**裁剪结果，不代表上游没有**。
- **计数口径**：`artifacts/inspect_strata_session.log` 是第 3 次模型调用之前的**中途快照**（2 会话 / 8 消息 / 3 条 ledger）；`artifacts/inspect_strata_session_final.log` 是全部测试结束后的**最终快照**（3 会话 / 13 消息 / 5 条 ledger）。本文一律采用最终快照，中途快照仅用于说明 toolRequest / toolResponse 的字段结构。
- 文档一致性检查不等于能力证明（[README](../../README.md) 第 4 条边界）。`CLAIM` 一律不与 `FACT` 混写。

---

## 2. 能力全景（按域）

### 2.1 交付形态与嵌入

- `CLAIM`：macOS / Linux / Windows 原生桌面 + 完整 CLI + 可嵌入 API（`README.md:25`）；GDK 可复用 runtime 嵌入自有产品（`documentation/docs/gdk/index.md:10-16`）；UniFFI Python / Kotlin SDK（`crates/goose-sdk/README.md:1-10`）；`goose serve` 远程（`docs/guides/remote-goose-server.md:9-47`）；Roaming P2P ACP transport（`docs/guides/roaming-agents.md:35-59`）。
- 源码可回读：`crates/goose-cli/src/cli.rs:806-1227` 的 `Command` 枚举共 **21 个变体**（含 2 个 hidden：`validate-extensions` / `mcp-probe`）；本次裁剪构建的 `--help` 只列出 **18 个顶层子命令**（证据包 F3）。差异来自 feature 门控与 hidden 标记，`roam` / `serve` / `update` / `local-models` / `schedule` 均由 feature 门控；`crates/` 下 15 个 crate。
- `FACT/A`：本次仅编译运行 CLI（1.58.0）；`goose acp` stdio 与 `goose serve` HTTP/WS 均独立启动并完成 `initialize`。desktop / Electron / GDK / SDK / Roaming **未实测**。
- 判定：广度有源码依据；三形态中仅 CLI 面被本机验证。

### 2.2 模型与 provider

- `CLAIM`：README 称 "15+ providers"（`README.md:27`）；清单页实列 **47 家**（`docs/getting-started/providers.md:25-71`）；支持把外部 ACP agents 当 provider（`docs/goose-architecture/goose-architecture.md:40-42`）；本地 GGUF / llama.cpp / MLX 推理（`crates/goose-local-inference/README.md:1-17`）。
- 源码可回读：`crates/goose/src/providers/` **59 个 `.rs` 模块**；factory 约 36 个显式注册 + 声明式注册 + 自定义（`providers/init.rs:64-183,233,248`）。
- `FACT/A`：用 `GOOSE_PROVIDER=openai` + `OPENAI_BASE_URL` 接内网 OpenAI-compatible 服务，真实推理与模型驱动的工具调用均跑通；ACP `configOptions` 列出约 100 家 provider、数十个模型。
- 判定：**"15+" 是低估的宣传下限**，实际清单 47 家、源码 59 模块；本次实证只覆盖 OpenAI-compatible 一条路径。

### 2.3 扩展与 MCP 生态

- `CLAIM`："70+ extensions via MCP"（`README.md:27`）；MCP 是扩展互操作协议、`interface / agent / extensions` 三组件模型（`docs/goose-architecture/goose-architecture.md:11-28`）；built-in + 外部 + 自定义、MCP Roots / OAuth / deeplink；Code Mode（LLM 写 JS 批量调用工具）。
- 源码可回读：`documentation/docs/mcp/` 实测 **71 个 md 页**；随二进制 bundled 的 MCP server 仅 **4 个**（`crates/goose-mcp/src/mcp_server_runner.rs:7-11`：AutoVisualiser / ComputerController / Memory / Tutorial）；platform extensions 约 12 项（`agents/platform_extensions/mod.rs:33-215`）。
- `FACT/A`：`mcp-probe` 离线列出 4 个 bundled server / 16 个工具；`docx_tool` 按调用方给定的任意绝对路径写入成功。
- 判定：宣称的 70+ 指**文档收录的第三方 MCP 集成**，内置是 4 个；口径不同，不算虚标。

### 2.4 工具执行与权限

- `CLAIM`：4 档模式，Completely Autonomous **默认** / Manual / Smart / Chat（`docs/guides/managing-tools/goose-permissions.md:27-36`）；工具级 Always Allow / Ask Before / Never Allow（`tool-permissions.md:33-39`）；`GOOSE_ALLOWLIST` 扩展白名单（`docs/guides/allowlist.md:7-17`）；读写分类是 "best effort ... interpreted by your LLM provider"（`goose-permissions.md:134-139`）。
- 源码可回读：`GooseMode` 定义 `Auto` 为 `#[default]`、文案 "Automatically approve tool calls"（`crates/goose-provider-types/src/goose_mode.rs:22-32`）；默认 Auto（`crates/goose/src/config/base.rs:1282`）；**ACP 链路** `permission_decision_from_mode` → `Auto = AllowOnce`、`Chat = RejectOnce`、`Approve | SmartApprove = None`（`crates/goose/src/acp/provider.rs:2388-2392`）。审批链路齐全：`permission_judge.rs`、`config/permission.rs`、`permission/permission_store.rs`、`agents/state_machine/tool_approval.rs`、`hooks/mod.rs`、`security/{scanner,egress_inspector,adversary_inspector,patterns}.rs`。
- `FACT/A`：`session/new` 返回 `modes.currentModeId = "auto"`；真实模型驱动 `shell · dir /b` 直接执行，**ACP 全程 0 个权限审批请求**（证据包 F10）。
- 判定：审批**机制齐全**但默认档把它们短路；整条安全链路是检测 / 启发式 / 审批型，不是 OS 强制型。

### 2.5 安全与隔离（对照最关键）

- `CLAIM`：**上游自己明确否认沙箱与目录边界**，且区分平台级陈述与示例级 warning：
  - 平台级：`docs/gdk/acp/index.md:83-87` — "Permission callbacks are not a sandbox: goose's configured mode determines when approval is requested, and its tools run with the backend's access to the machine."
  - 平台级：`docs/gdk/concepts/authentication.md:98-103` — "A working directory is not a boundary around what an agent or its tools can access."
  - 平台级：`docs/gdk/demos/top-goose.md:78` — "not a security sandbox"。
  - **示例级**（范围限于 GDK hello-world 示例，不外推为平台声明）：`docs/gdk/hello-world.md:29-33` — "without approval or sandboxing ... Choosing a working directory does not restrict what the shell can access"；`:413-416` 自述该示例刻意省略审批、沙箱、输出限制、compaction 与预算，且 shell 超时不保证清理后代进程。
  - 隔离手段是**外部** Docker（`docs/tutorials/goose-in-docker.md:8-13`）；检测型防护为 adversary mode（独立 LLM reviewer，fail-open）、prompt-injection detection、自托管分类 API（`docs/guides/security/**`）。
- 源码可回读：**未找到** seccomp / landlock / AppContainer / restricted token / chroot 等通用强制隔离。有限找到但**异用途**：附着外部已有 Docker 容器跑 MCP 扩展（`agents/container.rs:2-15`、`agents/extension_manager/stdio.rs:23-53`）、Win Job Object 仅进程树清理（`developer/shell_process.rs:94-184`）、DACL 仅用于凭据文件 owner-only（`providers/private_file.rs:358-391`）、iframe sandbox 仅 UI 层（`acp/templates/mcp_app_proxy.html:146`）。
- `FACT/A`：`docx_tool` 写任意绝对路径成功；`/health` `/status` 无认证且 CORS `*`；不带 Origin 的 WS 绕过 origin 校验；token 是 `/acp` 唯一认证。
- 判定：**文档声明、源码、实测三者一致**。上游诚实声明了边界，本次实测只是把它变成可回读的运行事实。

### 2.6 会话、上下文与资产

- `CLAIM`：命名 / 复制 / fork / 删除 / 导入导出、Desktop 与 CLI 共库、多活动会话并存（`docs/guides/sessions/session-management.md:11,29,282,331,337-457`）；1.10.0 起 `sessions.db`，旧 `.jsonl` 不再管理（`:266-267`）；auto-compaction（80% 或 225k tokens）、`/compact`、token / 成本追踪（`docs/guides/sessions/smart-context-management.md:20-30,90-99,265-266`）。
- 源码可回读：`sessions.db` **7 张业务表**（`crates/goose/src/session/session_manager.rs:1157-1232`：`sessions` / `messages` / `session_tags` / `usage_ledger` / `provider_inventory_entries` / `provider_inventory_models` / `schema_version`，另有 SQLite 内部表 `sqlite_sequence` 与 6 个索引）；`SessionType` **7 种**（User 默认 / Scheduled / SubAgent / Hidden / Terminal / Gateway / Acp，`:62-71`）；`goose_mode` 列默认 `'auto'`（`:1199`）。
- `FACT/A`：9 次 `mcp-probe` 留下 9 条 `hidden` `MCP Probe` 会话、0 messages，`session list` 不显示；3 次真实模型调用留下 3 会话 / 13 messages / **5 条 usage_ledger**（最终快照 `inspect_strata_session_final.log`）；超时 prompt 仍落用户消息；`turn-context`、模型 `thinking`、toolRequest / toolResponse 全部持久化。
- 判定：会话**持久化与上下文管理很完整**；但**资产治理**（写入收敛、临时产物清理、可见性、跨会话禁写）在文档宣称与源码中**均未找到**，实测反而观察到隐藏会话资产默认残留。

### 2.7 协议、自动化与运维

- `CLAIM`：ACP server + ACP agents as providers；recipes / subrecipes / scheduler / subagents / skills / plugins / hooks / slash commands（`docs/guides/context-engineering/**`、`docs/guides/recipes/**`）；匿名遥测 opt-in 默认 false（`docs/guides/usage-data.md:11-24`）；桌面自动更新与 `goose update --canary`；macOS / Linux / Windows。
- 源码可回读：hooks 覆盖 PreToolUse / PostToolUse / BeforeShellExecution / AfterFileEdit 等 8 类事件；上述命令大多 feature 门控。
- `FACT/A`：ACP 扩展方法 `session/list`、`set_mode`、`set_config_option`、`close`、`delete` 运行时可用；`recipe` / `skills` / `schedule` / `completion` / `doctor` / `mcp-probe` 离线可跑；`update` / `local-models` 因裁剪返回 "unrecognized subcommand"。
- 判定：自动化面广，本次只验证无需模型的路径。

---

## 3. 声称 vs 实测：差距清单

| 类别 | 上游声称 | 本机实际 | 性质 |
|---|---|---|---|
| 数字口径 | "15+ providers" | 清单页 47 家 / 源码 59 模块 | 宣传下限，明显低估，非虚标 |
| 数字口径 | "70+ extensions" | `docs/mcp/` 71 页（第三方集成文档）；内置 4 个 server | 口径不同，非虚标 |
| 交付形态 | desktop / CLI / API 三形态 | 仅 CLI 编译运行 | 其余 `UNKNOWN` |
| 权限 | 4 档模式 + 工具级三档 | 默认 Auto 直接 `AllowOnce`，实测 0 审批请求 | 机制存在但默认短路 |
| 安全 | **文档主动否认沙箱** | 源码无通用强制隔离、实测任意路径可写 | **一致，非差距** |
| 会话资产 | 未宣称治理能力 | `hidden` 会话残留、无清理 / 无写收敛 | **能力空位** |
| 认证 | `goose serve` 有 secret key | `/health` `/status` 无认证、CORS `*`；不带 Origin 的 WS 可绕过 | 实测补充了文档未强调的边界 |
| 命令缺失 | `update` / `local-models` / `code-mode` / `roaming` | 本次构建中不存在 | **裁剪结果**，不代表上游没有 |

**实测发现、上游文档未强调的事实**：默认 `auto` 下工具直接执行且无审批请求；内置 MCP 工具接受任意绝对路径写入；临时探查产生不可见的持久会话资产；辅助路由无认证且 CORS 全开。这些是 `FACT/A`，来源是[证据包](probes/2026-11-08-goose/INDEX.md)，不是从文档推断。

---

## 4. 与 apiarist 计划 / 功能的对照

### 4.1 定位差异

apiarist 是「单用户、本机长期在线的个人 agent 工作台」（[product.md](../product.md):7），goose 是「通用、可扩展、跨平台的 agent 平台」。U7 / U8 / U4 已裁定自研内核、原生 GUI、仅远端模型，**不是同一赛道的功能比拼**。下表的「关系」列只描述边界取向，不构成对上游的评价。

### 4.2 逐项对照矩阵

| apiarist 目标（依据） | goose 现状 | 关系 | 依据 |
|---|---|---|---|
| 单用户本机常驻内核、唯一有状态方（[architecture.md](../architecture.md):11） | desktop / CLI / API 三形态，GDK 可嵌 runtime | 架构取向不同 | `README.md:25`、`gdk/index.md:10-16` |
| 原生 GUI，不做浏览器（U8） | Electron 桌面 + MCP UI / iframe | **apiarist 明确不做** | [product.md](../product.md):75 |
| 仅远端模型、本机不推理（U4） | local-inference / Ollama / GGUF / MLX | **apiarist 明确不做** | [product.md](../product.md):76-77 |
| 只绑 loopback、单通道 ACP（[architecture.md](../architecture.md):19-20） | `serve` 支持 TLS / secret / 远程，Roaming P2P | apiarist 主动收窄 | `remote-goose-server.md:9-47` |
| **默认写面收敛到会话目录**（U10 / ADR 0004 D1） | 源码未找到写路径约束；文档称「工作目录不是边界」 | **核心价值空位** | `gdk/concepts/authentication.md:102-103` |
| **跨会话禁写 + 写意图仲裁**（U11 / D2） | 源码全局检索未找到 `write_intent` / `lease` / 跨会话禁写 | **核心价值空位** | 证据包 F7、`security.md` 对照 |
| **平台侧强制资产治理、冷归档默认全留**（U12 / D3–D4） | `hidden` 会话残留、无清理宣称、无资产清单 | **核心价值空位 + 反例** | 证据包 F8 / F12 |
| OS 级沙箱作兜底（U9） | 上游明确不做、源码无通用实现 | apiarist 需自研 | [security.md](../security.md):74-89 |
| 工具进程零网络、出网经 L1 检索代理 | 扩展可自由出网 | apiarist 主动收窄 | [security.md](../security.md):66-72 |
| 不继承 autonomous 模式 | 默认 `Auto = AllowOnce` | **apiarist 明确不做** | [security.md](../security.md):28,94 |
| MCP 仅是可选工具接入方式之一 | MCP 是扩展主协议，生态 70+ | apiarist 不把跨宿主通用性当主目标 | [product.md](../product.md):74 |
| 上下文预算 C 轴（JIT / 限长 / compaction） | compaction 与 context revision 完整 | **工程经验可借鉴** | `goose-architecture.md:68-74` |
| ACP 单通道 + provider 抽象 + hooks | 成熟实现 | **协议 / 工程层可借鉴** | `goose-architecture.md:32-42` |
| 仅 Windows、单用户、无账号体系 | 三平台 + 遥测 + 自动更新 + 企业集成 | 广度非 apiarist 目标 | U8 |

### 4.3 四条实测反例 → ADR 0004 的裁定

| 实测 `FACT/A` | 对应裁定 | 说明 |
|---|---|---|
| F10 默认 `auto` 全程 0 个审批请求 | D4「平台侧强制，不依赖模型自觉」 | 审批机制再完整，默认档也可短路；治理不能放在模型侧 |
| F7 `docx_tool` 写任意绝对路径成功 | D1「默认写面收敛」 | 上游文档亦承认工作目录不是边界 |
| F8 / F12 `hidden` 会话残留、3 次调用留 13 条消息 | D3 / D4 资产生命周期与可见性 | 探查产物默认持久且对用户不可见 |
| F6 `/health` 无认证、不带 Origin 的 WS 绕过 | [ADR 0003](../decisions/0003-native-gui-and-reference-only.md) 原生 GUI + loopback 收窄 | 浏览器侧 Origin / CORS 不构成非浏览器客户端的边界 |

### 4.4 上游公开声明不做、而 apiarist 要做（价值空位）

1. **OS 级强制隔离**——上游平台级文档明确「权限回调不是沙箱」，源码无通用实现。
2. **写入路径收敛到会话目录**——上游明确「工作目录不是边界」，源码无写约束。
3. **跨会话目录禁写 + 共享路径写意图仲裁**——源码全局检索未找到，文档未宣称。
4. **会话资产治理与改动透明度**（冷归档、默认全留、成果升级、资产清单、软删除回收区）——文档未宣称，实测观察到残留。
5. **不提供全局 autonomous 绕过开关**——上游默认档即自动批准。

> 这五项**无法靠复用上游获得**，与 U7「内核与视图自研」一致。措辞应是「上游公开不做的部分由 apiarist 自研」，不是「补齐 goose 缺失的功能」。

### 4.5 可借鉴 vs 明确不做（分开列，避免误读）

- **可借鉴（仅限协议与工程经验，不 fork、不整棵复用）**：ACP 单通道与能力协商、provider 抽象与注册模型、扩展 / hooks 事件模型、context revision 与 compaction、usage ledger、错误回传给模型继续（`goose-architecture.md:61-65`）、`sessions.db` 的消息与用量表设计。
- **明确不做**：Electron / WebView / 文档站、本地推理、MCP 跨宿主通用性作为主目标、多平台与 Roaming、70+ 扩展生态、autonomous 模式、外部容器隔离方案。依据 [product.md](../product.md):70-82 与 U4 / U7 / U8。

### 4.6 本次分析发现的既有文档待校正项（**不擅自改**）

1. [security.md](../security.md):28 写「上游 `GooseMode::Auto` 会经 `--yolo` 绕过批准与沙箱（`FACT/A`）」——**有源码依据，但缺适用域限定**。`--yolo`（`--dangerously-bypass-approvals-and-sandbox`）出现在 goose 把**外部 Codex CLI 当 provider** 的路径（`crates/goose/src/providers/codex.rs:88-107`）；而 goose **自身 ACP 链路**的 Auto 是 `permission_decision_from_mode → AllowOnce`（`crates/goose/src/acp/provider.rs:2388-2392`），机制不同但结论相同。建议补一句适用域，并补入本次实测 F10 作为更直接的 `FACT/A`。
2. [security.md](../security.md):87「未见 agent 工具的 OS 沙箱实现」结论仍成立，建议补限定：存在附着外部 Docker 容器跑 MCP 扩展、Win Job Object 进程树清理、凭据文件 DACL、iframe sandbox 等**异用途机制**，均非通用强制隔离。
3. [upstream.md](upstream.md):72 与 [evidence.md](evidence.md):97 的 `UNKNOWN` 已由证据包 F1 / F6 闭环，可升 `FACT/A`。

> 以上三条是**代理分析建议**，非用户裁定；本文未修改这三份既有文档。

---

## 5. 结论与仍 UNKNOWN

### 5.1 对照结论

- 差异不在功能数量，在**写入面与治理责任归属**：goose 把边界交给使用者并明确告知，apiarist 把边界交给平台强制（U12 / D4）。
- 上游的能力广度（provider、扩展、形态、自动化）**不应变成 apiarist 的追赶清单**；[product.md](../product.md) 的非目标已把其中大部分排除。
- apiarist 真正需要自研的是上游**公开不做**、且需要 OS 级强制力的部分（第 4.4 节），这与 U7 一致。

### 5.2 对计划的输入（不改任何裁定）

- ADR 0004 第 8 节的 `OPEN` 中，「会话目录 + 跨会话禁写 + OS DACL」是**上游完全无参照**的一组，建议优先做可运行验证；C 轴上下文预算有成熟工程经验可参照，优先级可低于 D 轴。
- 本文只提供事实输入，**不产生新的 `OPEN` 结论，也不把代理建议写成 `DESIGN` 定型**。

### 5.3 仍 `UNKNOWN`（不得写成能力）

全量 default features（llama.cpp / cmake / sigstore / roaming）可构建性；Electron 桌面与 GDK / SDK；本地推理；Roaming；adversary mode / prompt-injection detection 的实际效果；`smart_approve` 的具体判定实现；`approve` / `chat` 模式的审批行为；ACP 链路越界写入是否被拒（本次只跑只读命令）；多会话并发写冲突；性能与内存曲线；快照对应的上游 commit / tag；内网模型服务的能力上限。

---

## 6. 关联

[README](../../README.md) · [product.md](../product.md) · [architecture.md](../architecture.md) · [security.md](../security.md) · [upstream.md](upstream.md) · [evidence.md](evidence.md) · [ADR 0003](../decisions/0003-native-gui-and-reference-only.md) · [ADR 0004](../decisions/0004-session-workspace-and-asset-governance.md) · [实机证据包](probes/2026-11-08-goose/INDEX.md)
