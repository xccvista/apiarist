# 09 CLI 与运维

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：当前 CLI --help 与运行手册。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `FACT`（命令树、参数、输出、退出码、启动/停机行为取自 2026-11-26 源码）；`TARGET` / `OPEN` 分项标注 |
| 代码锚点 | [apiarist-cli/main.rs](/crates/apiarist-cli/src/main.rs) · [server/mod.rs](../../../crates/apiarist-core/src/server/mod.rs) · [client/mod.rs](../../../crates/apiarist-core/src/client/mod.rs) · [config/mod.rs](../../../crates/apiarist-core/src/config/mod.rs) · [paths.rs](/crates/apiarist-core/src/paths.rs) |
| 本文范围 | `apiarist` 命令树与参数、内核启动/停机、数据目录与配置、环境变量、输出与退出码、日志与诊断、常见运维处置 |
| 不在本文 | 协议方法字段（03）、轮次与超时（04）、存储与恢复细节（05）、授权判定（06） |

---

## 1. 定位

CLI 是 **V0 临时客户端 + 内核启动器**：

- 与原生视图走**同一条** loopback WebSocket、**同一套** JSON-RPC 与**同一个**客户端实现（`apiarist_core::client`）。
- 视图落地后，CLI 降级为**调试与应急入口**，但协议不会分叉。
- 除 `apiarist serve` 外，所有子命令都是**纯客户端**：不加载配置、不打开状态库、不自动拉起内核。

```mermaid
flowchart LR
    CLI["apiarist <subcommand>"] -->|"读 endpoint.json"| EP["{port, token, pid}"]
    EP -->|"ws://127.0.0.1:{port}/ws"| K["apiarist serve"]
    K --> DB["apiarist.db"]
    K --> TR["trash/"]
    K --> MCP["MCP 子进程"]
    V["apiarist-view"] -->|"同一通道"| K
```

读图要点：CLI 与视图是**同级客户端**，没有特权通道；运维命令能做的事，视图原则上也能做。

---

## 2. 命令树

```mermaid
flowchart TB
    C["apiarist"]
    C --> S["serve"]
    C --> SE["session"]
    C --> CH["chat --session? <text>"]
    C --> M["model"]
    C --> MC["mcp"]
    C --> P["project"]
    C --> O["orch"]
    C --> A["asset"]
    C --> K["knowledge"]

    SE --> SE1["new [--dir <绝对目录>]"]
    SE --> SE2["list"]
    SE --> SE3["workspace <id> [dir]"]
    SE --> SE4["show <id>"]
    SE --> SE5["close <id>"]
    SE --> SE6["delete <id>"]
    SE --> SE7["cancel <id>"]
    SE --> SE8["rename <id> <name>"]

    M --> M1["add <id> --base-url <url> [--name] [--api-key] [--model ...] [--default]"]
    M --> M2["list"]
    M --> M3["check <id>"]
    M --> M4["default <id>"]
    M --> M5["use --session <id> <endpoint> <model>"]

    MC --> MC1["list"]
    MC --> MC2["reload [name]"]
    MC --> MC3["enable <name> [--disable]"]

    P --> P1["list / new / use / rename / delete"]
    O --> O1["scopes / start / pause / resume / cancel / events / reset"]
    A --> A1["list / add / show / preserve / archive / restore / delete / purge / clear / ref"]
    K --> K1["summary / spec-list / spec-new / sources / source-add / source-edit"]
    K --> K2["snapshots / lock / revoke / show / card-add"]
```

全局只有 clap 自带参数：

| 参数 | 行为 |
|---|---|
| `-h` / `--help` | 打印帮助并退出 0 |
| `-V` / `--version` | 打印版本并退出 0 |
| 无子命令 | clap 报错并退出 2 |

**没有**全局 `--data-dir`、`--config`、`--log-level`、`--json`；数据目录与配置只能通过环境变量控制（§5）。

---

## 3. 退出码与输出契约

| 情况 | 退出码 | 输出 |
|---|---|---|
| 成功 | 0 | 人类可读文本（多为中文） |
| 任意 `anyhow::Error` | 1 | `Error: <消息>` 到 stderr |
| clap 参数错误 | 2 | clap 帮助到 stderr |
| 内核不在运行 | 1 | `Error: 未找到运行中的内核（…/endpoint.json）；请先执行 apiarist serve` |

**输出不是稳定 API**（`FACT`）：

- 只有 `mcp` 三个子命令输出 pretty JSON；其余子命令是面向人的表格/句子，字段与对齐会随实现变化。
- `session list` 用固定列宽（ID 38、状态 8、消息 6），不转义名称里的宽字符。
- `model check` 用 `{:?}` 打印模型数组（Rust Debug 格式，带引号）。
- `session new` 打印会话 id、工作目录，再打印 `[模型]` / `[上下文]` 两行预检结果。

`TARGET`：增加 `--json` 机器可读输出与稳定字段；在此之前脚本解析 CLI 文本属于未支持用法。

---

## 4. `apiarist serve`：内核启动与停机

### 4.1 启动顺序

```mermaid
flowchart TD
    A["ensure_data_dir()：建目录 + 0700"] --> B{"endpoint.json 存在且端口可连？"}
    B -->|是| C["报错退出：已有内核实例在运行（端口/pid）"]
    B -->|否| D["Store::open：PRAGMA + 迁移（失败即退出）"]
    D --> E["ModelManager / Broker / McpRegistry"]
    E --> F["apply_config：加载 apiarist.toml → 写端点 → 拉 /models（8s 超时）"]
    F --> G["mcp.connect_all()：单个失败只告警（20s 超时）"]
    G --> H["bind 127.0.0.1:0（随机端口）"]
    H --> I["write endpoint.json{port,token,pid}"]
    I --> J["打印启动信息，进入 serve"]
```

关键事实：

| 项 | 行为 |
|---|---|
| 监听 | 只绑 `127.0.0.1`，端口 `0`（OS 分配） |
| 单实例 | 仅靠 `endpoint.json` + 400 ms 端口探测；**没有文件锁** |
| 配置时机 | 配置在**绑定端口之前**加载，避免客户端连上时端点尚未入库 |
| 配置失败 | 打印「警告: 配置加载出错」，继续启动（空配置） |
| MCP 失败 | 单个 server 标 `unavailable`，不阻断启动 |
| 状态库失败 | 迁移/打开失败 → `serve` 直接退出 |
| 端口占用 | `bind` 失败 → 退出并打印 OS 错误 |
| token | 两个 UUID simple 拼接（64 位十六进制），写入 `endpoint.json` |
| 输出 | 三行：WS 地址、状态库路径、「按 Ctrl-C 退出」 |

### 4.2 停机

| 触发 | 路径 |
|---|---|
| Ctrl-C | `tokio::signal::ctrl_c` → watch 置位 |
| SIGTERM（Unix） | `SignalKind::terminate` → watch 置位 |
| `kernel/shutdown` RPC | 延迟 120 ms 置位，让响应先发出（视图关窗用） |
| 所有 WS 连接 | 订阅 shutdown，收到变化即断开，避免 graceful shutdown 被长连接拖死 |

收尾顺序（`FACT`）：

1. 停止 axum serve。
2. `mcp.shutdown()`：关 stdin → 限时等待 → kill。
3. 删除 `endpoint.json`。
4. 退出码 0。

**异常路径**：

- 进程被 `SIGKILL` / 强杀：不会执行收尾，`endpoint.json` 与 `kernel.pid` 残留；下次视图启动按 `kernel.pid` 判定归属（`FACT`，P0-3）：属于已死视图的内核被终止进程组后重拉，外部内核只复用、不误杀，进程活着但端口不可达时拒绝自动接管。
- Windows 无 SIGTERM：视图关窗依赖 `kernel/shutdown`；若视图直接崩溃，内核存活取决于 Job Object（Windows）；Linux 由 `PR_SET_PDEATHSIG` 与启动时的残留回收共同兜底。

---

## 5. 数据目录、配置与环境变量

### 5.1 数据目录

优先级：`APIARIST_DATA_DIR` → `%LOCALAPPDATA%/apiarist` → `~/.apiarist` → `./.apiarist`。目录内容与权限见 05 §2。

### 5.2 配置文件

`apiarist.toml` 查找顺序（`config.rs L47-L62`（旧稿；[模块入口](../../../crates/apiarist-core/src/config/mod.rs)））：

1. `$APIARIST_CONFIG` 指定的路径；
2. 当前目录逐级向上；
3. 可执行文件目录逐级向上；
4. `<data_dir>/apiarist.toml`。

找到第一个存在的文件即停止。**找不到不是错误**，此时只依赖 `apiarist model add` 写入的库内端点。

最小示例：

```toml
[[provider]]
name = "local"
base_url = "http://127.0.0.1:8000/v1"
api_key = "env:APIARIST_API_KEY"      # 推荐；也可写明文
models = ["qwen3-32b"]
default = true
tool_profile = "auto"             # auto | generic | qwen3_strata

[[mcp]]
name = "files"
command = "npx"
args = ["-y", "@modelcontextprotocol/server-filesystem", "/tmp"]
timeout_secs = 120
```

`api_key` 支持 `env:VAR` 引用；变量未设置或为空时视为无密钥（不发送 Authorization）。MCP 的 `env` 表同样支持 `env:VAR`，未设置时跳过该项。

### 5.3 环境变量总表

| 变量 | 作用域 | 作用 |
|---|---|---|
| `APIARIST_DATA_DIR` | 内核 / CLI / 视图 | 覆盖数据根目录 |
| `APIARIST_CONFIG` | 内核 | 指定 `apiarist.toml` |
| `APIARIST_KERNEL_EXE` | 视图 | 指定要拉起的 `apiarist` 可执行文件；不存在则启动失败 |
| `APIARIST_SHELL` | 内核工具 | 覆盖 Linux 下 `run_script` 的 shell（仍固定 `-lc`） |
| `APIARIST_VIEW_START` | 视图 | 启动时进入指定一级视图（调试用） |

---

## 6. `session` 子命令

| 命令 | RPC | 关键行为 |
|---|---|---|
| `session new [--dir D]` | `session/new` | 立即返回；按库内缓存挑默认端点；`--dir` 须为**已存在的绝对目录**；自动分配时创建 `workspaces/<id>`；打印预检摘要；在线校验后台跑 |
| `session list` | `session/list` | 表格：ID / 状态 / 消息数 / 名称 / 工作目录；空库打印「（暂无会话）」 |
| `session workspace <id> [dir]` | 无参：`session/load`；有参：`_apiarist/session/workspace` | 无参时顺带拉全部消息（只为显示路径，代价偏高）；改绑校验见 06 §8.4 |
| `session show <id>` | `session/load` + `session/profile` | 打印会话元信息、档位与实际思考强度、提示，再逐条打印消息（`[时间] role: content`） |
| `session close <id>` | `session/close` | 只置 `status=ended` 与 `ended_at`，不删消息 |
| `session delete <id>` | `session/delete` | 事务删除消息与会话；撤销该会话全部授权记忆；**不可恢复** |
| `session cancel <id>` | `session/cancel` | 置取消位；返回 `active` 表示是否确有活跃轮 |
| `session rename <id> <name>` | `_apiarist/session/rename` | 只改名；首轮对话仍会自动按内容改名（仅当消息数为 0 时） |

`session show` 的档位行是**实际生效值**：`effortEffective` 与 `effortRequested` 不同时会打印「请求 x → 实际 y」，避免把归一化后的值误读为用户的选择。

> `session delete` 不取消进行中的轮次（§10 流程 C）。删除后该轮后续写消息会因外键失败而报错。

---

## 7. `apiarist chat`

`apiarist chat [--session ID] <text>` 是最小交互入口：

| 步骤 | 行为 |
|---|---|
| 1 | `Client::connect()`；无内核直接报错 |
| 2 | 未给 `--session` → 先 `session/new`（默认端点） |
| 3 | `session/prompt`，流式打印 `session/update.delta.text` |
| 4 | `tool/update`：`[工具] 名称 参数 …` / `[工具结果] 名称 ok=… 输出前 600 字` |
| 5 | `permission/request`：终端交互，`1` 允许一次 / `2` 本会话允许 / 其它（含 EOF）拒绝 |
| 6 | 结束后打印一行：会话 / 结束原因 / 字数 / 工具回合 / 工作目录 |

**已知限制（`FACT`）**：

- 一次只发一轮；没有 REPL，多轮要重复执行并带 `--session`。
- 没有 Ctrl-C 处理：中断的是 CLI 进程，**不会**向内核发 `session/cancel`；该轮在内核侧继续跑完并落库。
- 授权超时 300 s 期间终端一直阻塞；stdin 关闭按拒绝处理。
- 终端展示会剥离 ANSI / `\r` / 零宽 / 双向控制符（`plain_text`），与视图的 `safe_text` 同口径。

`TARGET`：`chat` 增加信号处理（Ctrl-C → `session/cancel` 并等待收尾）与可选 REPL。

---

## 8. `model` 与 `mcp` 子命令

### 8.1 `model`

| 命令 | RPC | 说明 |
|---|---|---|
| `model add <id> --base-url <url> [--name] [--api-key] [--model ...] [--default]` | `_apiarist/model/add` | 新增或更新；`id` 同时是端点主键与凭据库 account；API key 写入系统凭据库，库内只存引用 |
| `model list` | `_apiarist/model/list` | `id / 名称 / base_url / 默认=… / 模型=… / 密钥=已存凭据库或无` |
| `model check <id>` | `_apiarist/model/check` | `连通=… / 详情 / 模型清单`；用于排查 401/404/DNS/超时 |
| `model default <id>` | `_apiarist/model/default` | 事务内清旧默认、置新默认 |
| `model use --session <sid> <id> <model>` | `_apiarist/model/use` | 会话级切换；模型必须在端点缓存清单内 |

`model add --api-key` 会把密钥交给内核写入凭据库；命令历史/进程列表可能留下明文（`OPEN`：是否只接受 `env:` 引用）。

### 8.2 `mcp`

| 命令 | RPC | 说明 |
|---|---|---|
| `mcp list` | `_apiarist/mcp/list` | pretty JSON：servers / excluded / 工具计数 / 预算告警 |
| `mcp reload [name]` | `_apiarist/mcp/reload` | 重连并重新发现；定义变化会撤销该 server 授权 |
| `mcp enable <name> [--disable]` | `_apiarist/mcp/enable` | 运行时启停；不写回 `apiarist.toml`，重启恢复配置值 |

MCP 语义见 07 §8–§11。

### 8.3 `project` / `orch` / `asset` / `knowledge`

| 命令 | RPC | 说明 |
|---|---|---|
| `project list` / `new` / `use` / `rename` / `delete` | `project/*` | 项目作用域；`session list` 仍按全局，项目过滤是 `TARGET` |
| `orch ...` | `orchestration/*` | Scope / Task / 事件 / 暂停 / 恢复 / 取消 / 重置；见 15 |
| `asset list [--state] [--kind] [--query]` | `asset/list` | 输出配额行 + 资产表；`state` 缺省显示全部 |
| `asset add <path> [--purpose] [--artifact]` | `asset/register` | 路径必须存在且为绝对文件；项目设了 `root_dir` 时必须在项目目录内；同路径活跃资产幂等返回 |
| `asset show <id>` | `asset/get` | 目的、来源会话、引用信号、时间线、**可删除条件** |
| `asset preserve` / `archive` / `restore` | `asset/{preserve,archive,restore}` | 状态机迁移；恢复回收项时原路径已存在会拒绝覆盖 |
| `asset request-delete <id>` | `asset/request-delete` | 只登记高风险收件箱项（payload 含 `assetId`），**不动文件**；批准后由内核执行删除 |
| `asset delete <id>` | `asset/delete` | 直接软删除：文件移入 `trash/assets/<project>/`，写 `trash_items`（默认 7 天窗口）；内部 / 测试入口 |
| `asset purge` / `clear <id>` | `asset/{purge,clear}` | 超期零引用 → 墓碑；保留期满 → L3 物理清除（不可逆） |
| `asset ref <id> --ref-id ...` | `asset/ref` | 引用信号；`scratch` 被引用自动升级 `artifact`，重复引用不重复计数 |
| `knowledge summary` | `knowledge/summary` | 账本水位、源文档 / 未派生、生效快照、撤销、待裁定 |
| `knowledge spec-new <name>` / `spec-list` | `knowledge/spec/*` | 需求是知识投影的归属单位 |
| `knowledge source-add <spec> <name> [--body|--body-file]` | `knowledge/source/create` | 源文档工作副本 |
| `knowledge source-edit <source> [--body|--body-file]` | `knowledge/source/update` | 先申请写意图（冲突拒绝），再标 `dirty=1`，**不改写已锁定快照**；审计含意图 id |
| `knowledge lock <spec> [--regenerate]` | `knowledge/snapshot/lock` | 已有生效快照时必须 `--regenerate`；`seq+1` |
| `knowledge revoke <snapshot>` | `knowledge/snapshot/revoke` | 只把 `locked` 改 `revoked`，历史全保留 |
| `knowledge show <snapshot>` | `knowledge/snapshot/get` | 冻结文档 + 知识卡 + 深链；`draft/conflict/unknown` 计为待裁定 |
| `knowledge pending [--project] [--spec-id]` | `knowledge/pending/list` | 未决知识卡（与需求链路同一查询） |
| `knowledge card-decide <card> [--status finalized]` | `knowledge/card/decide` | 定稿为吸收态；未决状态间可重分类 |

`asset/*` 与 `knowledge/*` 的写入都落审计；资产动作同时追加 `asset_events`。这两个命令组是内核 API / CLI 入口，**尚未**作为模型可调用的工具暴露（`TARGET`）。

### 8.4 `industry` / `inbox` / `audit` / `capability` / `schedule` / `settings`

| 命令 | RPC | 说明 |
|---|---|---|
| `industry contract` | `industry/contract` | 9 项内核能力 / 14 组声明 / 10 步接入 |
| `industry list [--include-deleted]` / `show <id>` | `industry/list|get` | 注册表、当前修订、草稿、最近历史 |
| `industry register <file>` / `edit <id> <file>` | `industry/register|edit` | `register` 写 rev 1；`edit` 生成 rev+1 草稿，正式修订不变 |
| `industry publish <id>` / `discard <id>` | `industry/publish|discard` | 发布为不可变修订；放弃草稿 |
| `industry delete|restore <id>` | `industry/delete|restore` | 软删除；绑定中的包拒绝删除 |
| `industry bind|unbind` | `industry/bind|unbind` | 项目绑定并记录 `industry_rev`；新会话固定该修订 |
| `industry import <file> [--confirm]` | `industry/import` | 先校验并给报告；`--confirm` 才写入（新增 rev1 / 已存在生成草稿） |
| `industry export --out <file>` | `industry/export` | 只导出正式修订，可往返导入 |
| `inbox list|count|add|decide` | `inbox/*` | risk / blocked / notice；只允许 `pending → 终态`；批准 `asset.delete` 条目时执行删除 |
| `inbox decide-batch [ids...] [--all] [--kind] <state>` | `inbox/decide_batch` | 按 ids 或当前项目全部 pending 批量裁定，返回实际迁移条数与批准副作用 |
| `audit list --action <prefix> --query <q>` | `audit/list` | 动作前缀、路径 / 会话 / 动作搜索，分页 |
| `audit export --out <file>` | `audit/export` | 导出保留原始字段（id / at / session / action / path / approval / hash / detail），并附 `chain_seq` / `prev_hash` / `chain_hash` 与链头 |
| `audit verify --input <file> [--alert]` | `audit/verify` | 回读重算 hash 链；失败退出非零，`--alert` 写入收件箱 notice 并记 `audit.chain.broken` |
| `capability list [--all]` / `show <kind> <id>` | `capability/list|get` | 列表只返回发现字段；`--activate` 读取 manifest 并计激活 |
| `capability add <kind> <id> <name> <manifest.json>` | `capability/register` | 校验后登记，**默认停用** |
| `capability enable <kind> <id> [--disable]` | `capability/enable` | 显式启停；停用立即生效 |
| `schedule list|create|enable|disable|delete|run|tick` | `orchestration/schedule/*` | cron 5 段；非法 cron 拒绝保存；暂停不触发；`tick` 为显式驱动 |
| `settings get` / `settings set <key> <json>` | `settings/get|update` | 合并默认值、范围校验、变更写审计 |

`industry/*`、`inbox/decide|decide_batch`、`capability/*`、`schedule/*`、`settings/update` 均写审计。内核启动即运行自动 tick 循环（默认 30s；`APIARIST_SCHEDULE_TICK_SECS` / `APIARIST_SCHEDULE_TICK_MS` 可调），`schedule/tick` 保留为手动驱动与验收入口；资产删除、项目归档、定时删除 / 停用已接入收件箱批准（申请 → 批准 → 执行）。

---

## 9. 运维处置

| 场景 | 判断 | 处置 |
|---|---|---|
| 启动报「已有内核实例在运行」 | `endpoint.json` 存在且端口可连 | 复用该内核，或先结束对应 pid |
| 启动报「未找到运行中的内核」 | 无 `endpoint.json` 或已删除 | 前台执行 `apiarist serve` |
| 视图启动失败 | 窗口闪退 | 查看 `<data_dir>/logs/view-startup.log`；确认 `APIARIST_KERNEL_EXE` 与同目录 `apiarist` |
| 状态库损坏 | `Store::open` 报错 | 停内核 → 用迁移备份替换 → 删 `-wal` / `-shm` → 重启（05 §10.2） |
| 模型 401/403 | `model check` 认证失败 | 检查 `api_key` / `env:` 变量；重跑 `model add` |
| 模型 404 / 400 模型不存在 | `model check` 显示清单 | `model add --model` 更新缓存，或 `/model` 换模型 |
| 429 限流 | `chat` 报「被限流」 | 等待后重试；本轮用户消息已落库，重发会重复一条 |
| 工具不出现 | `mcp list` 的 `excluded` | 按 07 §9.2 的原因收紧 server 的 `available_tools` 或换 server |
| 授权面板不出现 | 已记忆 / 工作目录内 | 正常；重启内核可清空全部记忆 |
| 视图断线 | 红点 + 原因 | 目前无重连，需重启视图（08 §13 V2） |
| 升级后旧库 | 启动日志无迁移输出 | 迁移自动执行；备份位于 `<data_dir>/apiarist-backup-v*.db` |

### 9.1 诊断信息采集清单（`DESIGN`）

排障时按顺序收集：

1. `apiarist serve` 的 stdout/stderr（当前唯一内核日志）。
2. `<data_dir>/endpoint.json`（**含 token，外发前必须打码**）。
3. `apiarist model list`、`apiarist mcp list`。
4. `apiarist session list` + 目标会话的 `apiarist session show`。
5. 状态库 `PRAGMA user_version` / `schema_version` 与最近备份文件名。
6. GUI：`logs/view-startup.log`、截图、`APIARIST_VIEW_START` 复现值。

---

## 11. 待补齐（`TARGET` / `OPEN`）

| 编号 | 类型 | 内容 | 来源 | 建议落点 |
|---|---|---|---|---|
| C1 | `TARGET` | `--json` 稳定输出与机器可读退出码 | 本文 §3 | 09 |
| C2 | `TARGET` | `chat` 的 Ctrl-C → `session/cancel` 与收尾等待 | 本文 §7 | 09 / 10 |
| C3 | `TARGET` | `apiarist doctor`：数据目录、库版本、端点连通、MCP 状态、残留进程一键自检 | 本文 §9.1 | 09 |
| C4 | `TARGET` | `apiarist backup` / `restore` / `gc` 命令，接线 `backup.keep` | 05 D9 | 09 |
| C5 | `TARGET` | 结构化日志（tracing）与轮转；当前只有 stdout/stderr | 本文 §9 | 09 / 05 |
| C6 | `TARGET` | `--data-dir` / `--config` 显式参数（当前仅环境变量） | 本文 §2 | 09 |
| C7 | `TARGET` | `session workspace` 查看路径时不拉全量消息 | 本文 §6 | 03 / 09 |
| C8 | `OPEN` | `--api-key` 是否只接受 `env:` 引用，避免命令历史泄露 | 本文 §8.1 | 13 汇总 |
| C9 | `OPEN` | 内核单实例是否改用文件锁（当前端口探测存在 TOCTOU） | 本文 §4.1 | 13 汇总 |
| C10 | `FACT` | Linux 下视图崩溃后内核残留的回收策略：`kernel.pid`（owner/view_pid）+ 启动时分类回收（P0-3，2026-11-29） | ADR 0012 / 架构 §1 | 已实现 |
