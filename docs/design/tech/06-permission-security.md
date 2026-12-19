# 06 权限与安全

> **技术参考 · 按编写时点阅读**。本篇 FACT、表结构、默认值、旧编号与缺口不自动延续。校对依据：安全基线与 NFR-S。回到[分册索引](README.md)或[现行指南](../../requirements/development-guide.md)。

| 项 | 内容 |
|---|---|
| 文档状态 | `USER`（2026-11-10 三档裁定）+ `FACT`（2026-11-26 源码）+ `DESIGN` / `TARGET` / `OPEN` 分项标注 |
| 代码锚点 | [permission/mod.rs](../../../crates/apiarist-core/src/permission/mod.rs) · [tools/auth.rs](/crates/apiarist-core/src/tools/auth.rs) · `tools/fs.rs`（旧稿；[模块入口](../../../crates/apiarist-core/src/tools/fs/mod.rs)） · [tools/exec.rs](/crates/apiarist-core/src/tools/exec.rs) · [tools/env.rs](/crates/apiarist-core/src/tools/env.rs) · [tools/mcp.rs](/crates/apiarist-core/src/tools/mcp.rs) · `mcp/registry.rs`（旧稿；[模块入口](../../../crates/apiarist-core/src/mcp/registry/mod.rs)） · [endpoint/mod.rs](../../../crates/apiarist-core/src/endpoint/mod.rs) · [permission_panel.rs](/crates/apiarist-view/src/permission_panel.rs) |
| 本文范围 | 威胁模型、信任边界、三档授权、路径与类别记忆、授权决策流程、门控时序、Broker 状态、审计、残余风险与不变量 |
| 不在本文 | 协议帧与方法表（03）、表结构（05）、工具输入输出契约（07）、OS 级沙箱（`OPEN`） |

---

## 1. 定位：授权层与隔离层必须分开声明

按 [安全基线](../../security.md) §1，安全分两层：

| 层 | 问题 | 当前状态 |
|---|---|---|
| **A 授权** | 这个动作**该不该**发生 | 已实现（本文主体） |
| **B 爆炸半径** | 动作出错时**能否不伤及 OS 与其他会话** | 仅工作目录与跨会话边界；OS 级沙箱 `OPEN`（ADR 0012 后置） |

**必须同时声明的结论**：

1. 批准弹窗只是**询问**，不是安全边界。内核自己执行路径检查（`gate_fs`）与授权检查（`Broker`），不依赖模型自觉，也不依赖客户端自报。
2. 用户批准的是「**这次要不要问**」，不是「**进程能做什么**」。`run_script` 一旦获批，子进程以当前用户身份运行，可读写工作目录之外、读取环境变量、发起网络连接，从而绕过文件、环境变量与 MCP 的门控。
3. 在 B 层落地前，任何文档与 UI 都不得宣称「已隔离」。

---

## 2. 威胁模型与信任边界

### 2.1 资产

| 资产 | 位置 | 受损后果 |
|---|---|---|
| 用户源码 / 工作目录文件 | 工作目录、任意可读路径 | 误改、误删、数据外泄 |
| 其他会话的私有工作区 | `data_dir/workspaces/<other>`、改绑目录 | 跨会话污染、越权读取 |
| 状态库 | `data_dir/apiarist.db` | 会话与审计泄露、篡改 |
| 模型密钥 | 系统凭据库（`service=apiarist`） | 密钥泄露、费用损失 |
| 握手 token | `data_dir/endpoint.json` | 本机伪造客户端、劫持内核 |
| 环境变量 | 进程环境 | 云凭据、令牌外泄 |
| 模型上下文 | 发往上游 provider | 数据出站、隐私泄露 |

### 2.2 信任边界

```mermaid
flowchart LR
    subgraph core["内核进程（唯一受信执行者）"]
        K["apiarist serve<br/>Store · Broker · McpRegistry · tools"]
    end
    V["视图 / CLI 客户端<br/>（同用户，裁定只是输入事件）"]
    W["工作目录文件内容<br/>（可能含恶意指令）"]
    P["模型服务（上游）"]
    S["MCP server 子进程"]
    OS["操作系统（同一 UID，全权限）"]

    V -->|"loopback + token：RPC / permission-reply"| K
    W -->|"作为工具输出进入模型上下文"| K
    K -->|"prompt / 工具结果"| P
    P -->|"模型输出（含 tool_calls）"| K
    K -->|"MCP JSON-RPC"| S
    K -->|"文件读写 / 子进程"| OS
    S -->|"自身能力，不经过门控"| OS
```

读图要点：

- 边界只有一条：**内核进程**。客户端、模型输出、工作目录内容、MCP server 全部不受信。
- 「内核受信」不等于「进程被隔离」：内核用当前用户身份读写文件、用 shell 执行命令；OS 不会替它兜底。
- MCP server 是独立进程，它的能力不受 `gate_fs` / `working_dir` 约束；内核只能约束「要不要调用它」，不能约束「它被调用后能做什么」。

### 2.3 明确不在防护范围

| 威胁 | 原因 |
|---|---|
| 同 UID 的其它本机进程 | 无 OS 级隔离；对方可直接读库、读工作目录 |
| 内核进程被注入 / 调试器附加 | 进程内约定失效 |
| 物理访问、内存取证 | 超出软件边界 |
| 供应链（依赖、模型服务、MCP server 本身） | 只做信任声明，不做完整性验证 |
| 用户主动批准后的破坏 | 授权模型的设计前提是「用户知情」 |

### 2.4 主要威胁路径

| 编号 | 路径 | 防线 | 残余 |
|---|---|---|---|
| T1 | 模型读工作目录外的敏感文件（`~/.ssh/id_rsa`） | `gate_fs` 目录外 → 授权请求，展示完整路径 | 用户误点「本会话允许」；`file_scope` 会记住父目录（§8.2） |
| T2 | 模型写其他会话目录 | `gate_fs` 硬拒绝，不提供批准选项 | 无（路径重叠在工作目录绑定时已校验） |
| T3 | 模型用 `run_script` 绕过文件门控 | 每次首个命令必须授权 | 「本会话允许」后同类命令不再询问（§8.3） |
| T4 | 模型读环境变量里的云凭据 | `get_env` 必须授权，审计只记名字 | 值进入模型上下文并上行到 provider |
| T5 | 工作目录内文件含提示注入，诱导模型越权 | 所有越权动作仍走门控；文件内容不改变授权结果 | 用户被社会工程说服而批准 |
| T6 | 恶意 MCP server 借工具调用做任意事 | 按单工具授权、展示完整参数、审计只记 hash | server 进程本身不受限（§13 R10） |
| T7 | 本机他人伪造客户端连接内核 | loopback + 握手 token；数据目录 `0700`；`endpoint.json` 显式 `0600` | 同机同用户进程仍可读（无 OS 级隔离） |
| T8 | 客户端伪造批准 | 内核只认 `permission/reply` + 已知 `requestId` + 枚举裁定 | 无连接级归属校验（§13 R6） |

---

## 3. 三档授权模型

### 3.1 档位定义（`USER` 裁定 2026-11-10）

| 档位 | 范围 | 交互 | 记忆粒度 |
|---|---|---|---|
| **档 1：目录内免确认** | 会话工作目录及其子树 | 不打扰 | 不需要记忆（每次直接 `Auto`） |
| **档 2：目录外按路径** | 工作目录之外的文件系统访问 | 弹授权卡片 | **路径前缀**（批准父目录后其子树免问） |
| **档 3：跨会话硬拒绝** | 写其他会话的工作目录 | **不弹卡片，直接拒绝** | 不存在（无法被批准） |

在档 2 之上，还有三个**按类别**记忆的维度：

| 类别 | `Need` | 记忆 | 记忆粒度 |
|---|---|---|---|
| 脚本执行 | `Need::Exec` | 本会话任一次批准后，后续命令免问 | 类别级 |
| 环境变量 | `Need::Env` | 本会话任一次批准后，后续读取免问 | 类别级 |
| MCP 工具 | `Need::Mcp { server, tool }` | 只记住这一个工具 | **单工具级** |

### 3.2 为什么这样切

用户裁定（2026-11-10）基于优先级判断：最常见的问题是**会话资产膨胀、并行写冲突、误删源码且操作不透明**，而不是「OS 权限导致系统爆炸」。因此：

- 目录内默认自由，避免把日常读写变成审批流水线（否则用户会无脑点允许，授权形同虚设）。
- 目录外按路径记忆，让「一个项目的多个文件」只问一次，同时不放开整盘。
- 跨会话写是纯破坏性且无正当场景，直接硬拒绝，连批准入口都不给。
- 脚本 / 环境变量天然跨路径，只能按类别记忆；这是**有意的宽松**，代价见 §13 R2。

### 3.3 判定点分布

| 判定 | 代码位置 | 是否进入 Broker |
|---|---|---|
| 路径解析与词法规范化 | `fs::resolve` / `fs::normalize` | 否 |
| 符号链接解析 | `fs::gate_path` → `fs::canonical` | 否 |
| 目录内免确认 | `fs::gate_fs` 的 `covers_path(target, working_dir)` | 否 |
| 跨会话写硬拒绝 | `fs::gate_fs` 的 `is_other_session` | **否**（先于授权） |
| 工作目录绑定时重叠校验 | `endpoint::assign_working_dir` | 否 |
| 授权记忆命中 | `Broker::remembered` / `covers` | 是 |
| 发起授权请求 | `Broker::ask` | 是 |
| 记录用户裁定 | `endpoint` 的 `permission/reply` → `Broker::reply` | 是 |
| 会话删除清空记忆 | `endpoint` 的 `session/delete` → `Broker::revoke_session`（内存 + `permission_grants` 级联 + 审计） | 是 |
| 授权记忆落库 / 撤销 | `Broker::persist_grant` / `permission/list` / `permission/revoke` | 是 |
| MCP 定义变更撤销 | `McpRegistry` → `Broker::revoke_mcp`（内存 + 库软撤销 + 审计） | 是 |

> 关键顺序（`FACT`）：`gate_fs` 先判「是否在本次会话工作目录内」，再判「是否其他会话目录」，最后才查记忆 / 询问。所以**不会出现「询问用户是否允许跨会话写」的卡片**——硬边界不可批准。

---

## 4. 授权相关数据类型

### 4.1 `Need`

| 变体 | 字段 | 含义 |
|---|---|---|
| `Fs { target, scope }` | `target: PathBuf` 实际目标；`scope: PathBuf` 「本会话允许」将记住的前缀 | 目录外文件系统访问 |
| `Exec` | — | 执行脚本 |
| `Env` | — | 读取环境变量 |
| `Mcp { server, tool }` | 字符串 | 调用某个 MCP 工具 |

### 4.2 `Decision`（客户端 → 内核）

| 线值 | 枚举 | 含义 |
|---|---|---|
| `allow_once` | `Decision::AllowOnce` | 只放行这一次 |
| `allow_session` | `Decision::AllowSession` | 放行并写入本会话记忆 |
| `deny` | `Decision::Deny` | 拒绝 |
| 其它 | 解析失败 | 内核返回 `decision 取值：allow_once \| allow_session \| deny` |

### 4.3 `Approval`（写入审计）

| 线值 | 来源 |
|---|---|
| `auto` | 目录内 / 本会话已记忆，**未打扰用户**（内部值，客户端不会发送） |
| `allow_once` | 用户选择「允许一次」 |
| `allow_session` | 用户选择「本会话允许」 |
| `denied` | 用户拒绝 / 授权超时 |

### 4.4 `PermissionRequest`（内核 → 客户端）

| 字段 | 类型 | 说明 |
|---|---|---|
| `requestId` | string（UUID v4） | 回复时的唯一键；不可猜测 |
| `sessionId` | string | 归属会话 |
| `kind` | string | `fs` / `exec` / `env` / `mcp` |
| `summary` | string | 一行标题（如「读取工作目录外的文件」） |
| `detail` | string | 具体路径 / 完整命令 / 变量名 / MCP 完整参数 JSON |
| `scope` | string | 「本会话允许」将记住的范围说明，或「根路径不记忆」的提示 |

`detail` 的构造点决定用户能否做出知情决定；当前各工具的构造见 §9.2。

---

## 5. 授权决策全流程

```mermaid
flowchart TD
    A["tools::execute(name, args)"] --> B{"工具类别"}
    B -->|"read_file / write_file / list_dir"| C["resolve() → gate_path()<br/>词法消解 ..，存在则 canonicalize"]
    C --> D{"covers_path(target, working_dir)?"}
    D -->|"是"| E["Allowed(Auto)<br/>不打扰用户"]
    D -->|"否"| F{"write 且 is_other_session(target)?"}
    F -->|"是"| G["Denied<br/>硬边界：不询问、不可批准<br/>写操作额外落 denied 审计"]
    F -->|"否"| H{"Broker::covers(session, need)?"}
    B -->|"run_script"| I["Need::Exec"]
    B -->|"get_env / list_env"| J["Need::Env（list_env 不走门控）"]
    B -->|"其他名字 → MCP"| K["Need::Mcp{server, tool}"]
    I --> H
    J --> H
    K --> H
    H -->|"命中"| L["Allowed(Approval::Auto)"]
    H -->|"未命中"| M["Broker::ask()<br/>登记 pending + 推 permission/request<br/>最长等待 300s"]
    M --> N{"收尾"}
    N -->|"allow_once"| O["Allowed(AllowOnce)"]
    N -->|"allow_session"| P["写入 grants<br/>（根路径不写）"] --> Q["Allowed(AllowSession)"]
    N -->|"deny"| R["Denied"]
    N -->|"300s 超时"| R2["Deny + resolved{reason:timeout}"]
    N -->|"轮次取消"| S["Cancelled<br/>ToolOutcome::cancelled"]
    G --> T["ToolOutcome::err<br/>提示写本会话目录"]
    E --> U["执行工具"]
    L --> U
    O --> U
    Q --> U
    U --> V["audit::record（尽力而为）"]
```

读图要点：

1. **目录内判定在授权之前**：工作目录内永远不弹卡片，也不产生授权记录；审计里体现为 `approval = auto`。
2. **硬边界在授权之前**：跨会话写不会进入 Broker，因此不存在「允许一次跨会话写」的状态。
3. **`allow_session` 可能写不进记忆**：若 `scope` 是盘符根 / UNC 共享根，`is_root_like` 为真，裁定仍按 `AllowSession` 执行本次操作，但**不写入路径记忆**，下次仍会询问。
4. **拒绝与超时都返回 `denied`**：工具输出会告诉模型「用户拒绝了」，模型应改用目录内方式或说明原因；内核不替用户重试。
5. **取消不是拒绝**：返回 `ToolOutcome::cancelled`，不产生审计，也不向模型解释为「用户拒绝」。

---

## 6. 门控时序

```mermaid
sequenceDiagram
    autonumber
    participant M as 模型（tool_calls）
    participant K as 内核 run_prompt
    participant G as gate_fs / authorize
    participant B as Broker
    participant C as 客户端（视图 / CLI）
    participant U as 用户
    participant F as 文件系统 / 状态库

    M->>K: tool_call(name, args)
    K->>G: execute → gate_fs / authorize
    G->>G: 目录内 / 跨会话 / 记忆判定
    alt 目录内或已记忆
        G-->>K: Allowed(Auto)
    else 需询问
        G->>B: ask(need, requestId)
        B->>B: pending.insert(requestId)
        B->>C: 通知 permission/request
        C->>U: 渲染授权卡片（允许一次 / 本会话允许 / 拒绝）
        U->>C: 点击「本会话允许」
        C->>K: 请求 permission/reply {requestId, decision}
        K->>B: reply(requestId, allow_session)
        B->>B: grants 写入（路径 / 类别 / 单工具）
        B-->>G: oneshot Decision
        G-->>K: Allowed(AllowSession)
    end
    K->>F: 执行工具（读 / 写 / spawn shell / MCP 调用）
    K->>F: audit::record（失败只打日志）
    K-->>M: tool 结果进入下一轮上下文
    Note over B,C: 300s 未回复 → Deny，推 permission/resolved{reason:"timeout"}<br/>轮次取消 → Cancelled，推 permission/resolved{reason:"cancelled"}
```

读图要点：

- 授权请求走**通知 + 普通请求回复**，不是反向 RPC，避免与客户端请求 id 空间冲突（03 §握手）。
- `pending` 在发帧**之前**登记，因此极快的回复不会丢；发帧失败时 `pending` 仍会由 300s 超时清理。
- 客户端断开不会中止等待：没有 `reply` 就等满 300s 再按拒绝处理，期间轮次一直阻塞（见 §13 R13）。
- 内核在 `ask` 结束的**所有**路径（超时、取消）与 `reply` 成功后都会推 `permission/resolved`（`reason` 分别为 `timeout` / `cancelled` / `resolved`），供客户端清除卡片；视图按 `requestId` 精确移除，不影响其它待处理请求。
- `permission/resolved` 经 `Broker` 的广播总线推给**每一条**已连 WS，而不只是发起本轮的连接：同一内核可挂多个窗口（视图多开、CLI 并存），只推发起端会让其它窗口的卡片永久停在「等待确认」，而那个 `requestId` 已经不存在了。

---

## 7. Broker 状态与生命周期

### 7.1 状态

```rust
pub struct Broker {
    pending: Mutex<HashMap<String, Pending>>,   // requestId → (oneshot 发送端, grant 草稿)
    grants:  Mutex<HashMap<String, Grants>>,    // sessionId → 已记忆凭证
}

struct Grants {
    paths: Vec<PathBuf>,          // 目录外路径前缀
    exec: bool,                   // 脚本执行类别
    env: bool,                    // 环境变量类别
    mcp: HashSet<(String, String)>, // 单个 (server, tool)
}
```

- `pending` 是**跨会话共享**的一张表；`grants` 按会话隔离。
- 两者都**只在进程内存**，没有落库（`permission_grants` 表未接线，见 05 §5.7）。

### 7.2 状态机

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Pending : ask() 登记 pending 并推送 permission/request
    Pending --> Idle : reply(allow_once) → oneshot 投递
    Pending --> Idle : reply(deny) → oneshot 投递
    Pending --> Remember : reply(allow_session)
    Remember --> Idle : grants 写入成功（根路径则跳过）
    Pending --> Idle : 300s 超时 → Deny + resolved(timeout)
    Pending --> Idle : 轮次取消 → Cancelled + resolved(cancelled)
    Idle --> Idle : covers()/remembered() 只读查询
```

读图要点：

- 任何一条路径结束后 `pending` 都会移除；`reply` 用 `remove` 取走发送端，超时收尾再用 `remove` 兜底，两者幂等。
- `reply` 对未知 / 已结束的 `requestId` 返回错误 `权限请求不存在或已结束`；客户端可据此清除本地卡片。
- `Remember` 不是独立状态，只是「投递裁定 + 写 grants」的组合；写 grants 失败不会回滚已放行的本次操作（内存写不会失败）。

### 7.3 撤销路径

| 触发 | 方法 | 影响范围 | 代码 |
|---|---|---|---|
| 删除会话 | `Broker::revoke_session` | 清空该会话全部 `paths` / `exec` / `env` / `mcp` | `session/delete` 分支 |
| MCP server 被禁用 | `Broker::revoke_mcp` | 清空**所有会话**中该 server 的全部工具授权 | `McpRegistry::enable(false)` |
| MCP server 连接失败 | `Broker::revoke_mcp` | 同上 | `McpRegistry::mark_unavailable` |
| MCP 工具定义变化 / 主动 reload | `Broker::revoke_mcp` | 同上，状态标 `changed`，提示需重新确认 | `McpRegistry::connect_one` |
| 进程退出 | — | 全部记忆丢失（无持久化） | — |

- `revoke_session` 不清 `pending`：正在等待的请求仍会完成，只是结果不再写入 grants 对应的会话（会话已删，写 grants 也无意义）。
- 没有「手动撤销某条授权」的入口（视图 / CLI 均无）→ `TARGET`（§14 P6）。

---

## 8. 记忆语义与边界

### 8.1 `covers_path` 的判定规则

```rust
fn key(p) = p.to_string_lossy().replace('/', "\\").to_lowercase()
// 相等 → 覆盖
// 否则 target 必须以 key(prefix) + "\\" 开头
```

| 规则 | 效果 |
|---|---|
| 按目录边界 | `/data/ab` 不会命中 `/data/abc` |
| 相等即覆盖 | 批准文件夹本身时，文件夹自身也免问 |
| 统一分隔符 | `/` 与 `\` 等价比较 |
| **大小写不敏感** | `C:\Data` 与 `c:\data` 视为同一前缀 |

> **平台事实（`FACT` + 风险）**：`covers_path` 没有 `cfg(windows)` 分支，在 Linux 上同样转小写。这带来两个后果：(a) 授权前缀比实际路径更宽（`/home/u/Proj` 覆盖 `/home/u/proj`）；(b) 工作目录判定可能把「仅大小写不同」的外部路径当成目录内，从而**免确认放行**。见 §13 R3。

### 8.2 `scope` 的计算

| 操作 | `scope` | 说明 |
|---|---|---|
| 读 / 写文件（`file_scope`） | 目标的父目录；若父目录的父目录为空（即目标是根下第一层），退化为目标自身 | 批准 `/srv/data/a.txt` 记住 `/srv/data`；批准 `/a.txt` 只记住 `/a.txt` |
| 列目录（`dir_op`） | 目录自身 | 批准「列 `/srv`」记住 `/srv` |
| 根路径 | 仍按上述计算，但 `is_root_like` 为真时**不写入记忆** | `/`、`C:\`、`\\server\share` |

`is_root_like` 的判定：去掉尾部分隔符后为空、为 `X:` 形式，或 UNC 共享根（反斜杠计数 ≤ 3）。

**示例表**：

| 会话工作目录 | 操作 | `scope` | 「本会话允许」后是否记住 |
|---|---|---|---|
| `/home/u/proj` | 读 `/home/u/notes.md` | `/home/u` | 是 → 整个 `/home/u` 免问 |
| `/home/u/proj` | 读 `/etc/passwd` | `/etc` | 是 → 整个 `/etc` 免问 |
| `/home/u/proj` | 列 `/srv` | `/srv` | 是 |
| `/home/u/proj` | 列 `/` | `/` | **否**（根路径） |
| `D:\work` | 读 `D:\a.txt` | `D:\a.txt` | 是（父目录为盘根，退化为文件） |
| `D:\work` | 列 `D:\` | `D:\` | **否**（盘符根） |

> 注意第 2、3 行：批准一个文件会记住其父目录。这是「按路径前缀记忆」的直接后果，不是缺陷，但用户需要在卡片上看清 `scope` 文案（`scope` 字段已明确写出「本会话允许将记住：…（其子树免问）」）。

### 8.3 类别记忆的宽松度

| 类别 | 一次批准覆盖 | 不受约束的部分 |
|---|---|---|
| `exec` | 本会话所有后续 `run_script` | 命令内容、工作目录、网络、环境变量、任意路径 |
| `env` | 本会话所有后续 `get_env` | 变量名（含云凭据） |
| `mcp` | 仅 `(server, tool)` 这一对 | 其它工具、其它 server、参数内容 |

- `exec` 与 `env` 是**类别级**：批准 `ls` 后，`rm -rf` 不再询问。
- MCP 刻意不按 server 记忆：外部 server 是独立进程，批准一个工具不代表批准同 server 的其它工具。
- `list_env` 免授权，只返回变量名；但变量名本身会暴露环境（如 `AWS_ACCESS_KEY_ID` 是否存在）。

### 8.4 跨会话硬边界

`fs::is_other_session` 的判定（仅 write 路径调用）：

1. 目标在 `workspaces_root` 之下 → 是（调用方已先排除本会话目录）。
2. 目标在任一 `session_dirs` 之下，且该目录 ≠ 本会话工作目录 → 是。

`session_dirs` 同时包含「当前改绑目录」与「历史自动分配目录」，因此：

- 改绑工作目录后，旧的自动目录仍被保护，本会话也不能写回去（`DESIGN`：避免旧私有区变成可写飞地）。
- 读取其他会话目录**不受硬边界保护**，仍走普通授权（用户可批准）——这是有意的：读他人目录不是静默破坏，写才是。

工作目录**绑定**时的额外校验（`assign_working_dir`）：

| 校验 | 目的 |
|---|---|
| 必须是已存在的绝对目录 | 避免相对路径歧义 |
| 不得与任何其它会话目录互相包含 | 防止「目录内免确认」踩到别人的私有区 |
| 不得是内核数据目录或其祖先 | 否则会顺带放开状态库、`endpoint.json`、日志与全部会话私有区 |
| 不得位于数据目录之内 | 自动分配目录之外，用户不能把工作目录指进 `data_dir` |

---

## 9. 工具风险与门控矩阵

### 9.1 风险分级

| 工具 | 默认门控 | 可触达范围 | 审计 | 风险 |
|---|---|---|---|---|
| `read_file` | 目录内免；目录外询问 | 当前用户可读的任意文件 | 无 | 中：敏感文件读取取决于用户是否批准；批准后值进入模型上下文 |
| `write_file` | 目录内免；目录外询问；跨会话硬拒绝 | 当前用户可写的任意文件 | `write` + `overwrite_snapshot` | 高：覆盖即破坏性；有回收区快照 |
| `list_dir` | 目录内免；目录外询问 | 任意可读目录（最多 500 条） | 无 | 低：只泄露结构 |
| `run_script` | **每次（类别记忆前）询问** | shell 内一切：文件、网络、进程、环境变量 | `exec`（命令只记 hash） | **最高**：获批后可绕过其余全部门控 |
| `get_env` | 每次（类别记忆前）询问 | 单个环境变量值 | `env_read`（只记名字） | 高：值进上下文并上行到 provider |
| `list_env` | 免授权 | 全部变量名 | 无 | 低：暴露软件与凭据存在性 |
| MCP 工具 | 每个 `(server, tool)` 首次询问 | 由外部 server 决定，内核无法约束 | `mcp_call`（参数只记 hash） | 高：能力不受沙箱约束 |

### 9.2 授权卡片展示的信息

| 工具 | `summary` | `detail` | `scope` |
|---|---|---|---|
| 读文件 | 读取工作目录外的文件 | 动作 + 完整路径 | 记住的父目录；根路径提示不记忆 |
| 写文件 | 写入工作目录外的文件 | 动作 + 完整路径 | 同上 |
| 列目录 | 列出工作目录外的目录 | 动作 + 完整路径 | 目录自身 |
| 脚本 | 执行脚本（`bash` / `powershell`） | 工作目录 + **完整命令** | 「本会话后续命令免问」 |
| 环境变量 | 读取环境变量 | **变量名** | 「本会话后续免问」 |
| MCP | 调用外部 MCP 工具 `<server>__<tool>` | server + 工具 + **完整参数 JSON** | 「仅此一个工具」 |

**视图侧的展示限制（`FACT`）**：`permission_panel` 对 `detail` 做 `clip(..., 500)`，超过 500 字符的部分不显示，且没有展开入口。MCP 参数较长时，用户可能在没看到关键字段（如目标路径、URL）的情况下批准。→ `TARGET`（§14 P5）。

---

## 10. 客户端与传输信任

| 控制 | 事实 | 评价 |
|---|---|---|
| 监听地址 | `127.0.0.1:0`（临时端口） | 仅本机 |
| 握手 | 首帧 `initialize` 携带 token；token 不进 URL | 与 03 一致 |
| token 生成 | 两个 UUID simple 拼接（64 位十六进制） | 不可猜测 |
| token 存放 | `data_dir/endpoint.json`，目录 `0700`；文件显式 `0600` | 同机同用户进程仍可读 |
| 单实例 | 旧 `endpoint.json` + 端口探测（400 ms） | 防止双内核写同一库 |
| 裁定校验 | `requestId` 必须存在于 `pending`；`decision` 必须是枚举值 | 无法用未知 id 注入 |
| 连接归属校验 | **无**：任意已握手连接都能回复任意 `requestId` | 依赖 requestId 不可猜测 + 单用户（§13 R6） |
| 视图文本 | `safe_text` 处理 summary / kind / scope | 防渲染注入 |

> 视图提交的批准只是**输入事件**：内核不信任客户端自报的 `sessionId`、路径或「已批准」状态，只接受 `(requestId, decision)`。

---

## 11. 审计与证据

详见 05 §8，本节只列与安全判定相关的口径：

| 场景 | 审计结果 |
|---|---|
| 目录内写 | `write`，`approval = auto` |
| 用户批准一次后写 | `write`，`approval = allow_once` |
| 本会话允许后写 | `write`，`approval = allow_session` |
| 覆盖且内容不同 | 额外 `overwrite_snapshot`，带旧 hash 与快照路径 |
| 跨会话写被拒 | `denied`，`detail.reason.hard_boundary = true` |
| 目录外写被用户拒绝 | `denied`，`detail.action = "write"` |
| 脚本执行（成功 / 失败 / 超时） | `exec`，命令只留 `command_sha256` / `command_len` / `exit_code`；超时带 `timeout = true` |
| 环境变量读取 | `env_read`，只留 `name` / `set` |
| MCP 调用 | `mcp_call`，只留 `server` / `tool` / `args_sha256` |
| 读文件 / 列目录 / `list_env` | **无事件** |
| 被取消的工具调用 | **无事件** |

**证据强度的边界（必须说明）**：

1. 审计是**尽力而为**：写入失败只打日志，不阻断操作。因此「审计里没有」不能证明「没有发生」。
2. 脚本只记 hash：可以从 hash 反查「是不是同一条命令」，但无法还原命令内容；需要原文时必须另外取证。
3. `denied` 事件的 `action` 列是 `denied`，真实动作在 `detail.action`；按 `action` 聚合时不要把两者混为一谈。

---

## 12. 不变量与验证

| 编号 | 不变量 | 强制点 | 验证 |
|---|---|---|---|
| I1 | 工作目录外的文件系统访问必须经过 `Broker` | 三个 fs 工具都先调 `gate_fs`，无旁路 | `gate_fs_enforces_directory_and_session_boundaries`（覆盖目录外询问、记忆后 Auto、取消） |
| I2 | 写其他会话目录不可批准 | `gate_fs` 在 `authorize` 之前返回 `Denied` | 同一测试断言写其他会话/自动根直接 `Denied` 且不产生授权请求 |
| I3 | 授权裁定只能来自 `permission/reply`，模型无通道 | 工具定义里没有「批准」类工具；`Broker::reply` 只由 `endpoint` 调用 | 代码走查 |
| I4 | 根路径 / 盘符根不进入路径记忆 | `ask` 内 `is_root_like` 跳过 `grants.paths.push` | 无专项测试（`TARGET`） |
| I5 | 会话删除清空全部授权 | `session/delete` → `revoke_session` | `revoke_session_clears_all_grant_kinds` |
| I6 | MCP 授权绑定单工具，定义变更即撤销 | `Grant::Mcp(server, tool)`；`revoke_mcp` 在变化 / 禁用 / 不可用时调用 | `covers` 单测；`revoke_mcp` 无专项测试（`TARGET`） |
| I7 | 审计不可改写 | 两个 `BEFORE` 触发器 | `record_inserts_and_triggers_still_reject_rewrite` |
| I8 | 数据目录 `0700`、库与 WAL `0600` | `ensure_data_dir` / `Store::open` / `restrict_db_perms` | `unix_permissions_for_data_dir_and_db` |
| I9 | 授权记忆只属于单会话 | `grants` 以 `sessionId` 为键 | `revoke_session_keeps_other_sessions` |

> 这些不变量是**进程内约定级**，不是 OS 强制。I1 / I2 / I4 缺少专项回归测试，是本系列点名的 `TARGET`；在补测之前，重构 `gate_fs` 的风险高于普通模块。

---

## 13. 残余风险

| 编号 | 风险 | 级别 | 现状 | 缓解 / 方向 |
|---|---|---|---|---|
| R1 | `run_script` 获批后可绕过文件 / 环境变量 / MCP 全部门控 | **高** | 设计即如此（ADR 0006）；类别记忆后不再询问 | 提示文案已写明「命令可触达沙箱外」；根治需 OS 沙箱（`OPEN`） |
| R2 | `exec` / `env` 类别记忆过宽 | **高** | 一次批准 → 本会话全部同类免问 | UI 上区分「允许一次 / 本会话」；`TARGET`：按命令前缀或白名单记忆 |
| R3 | Linux 上 `covers_path` 大小写不敏感 | 中高 | **已修复（2026-11-26）**：`covers_path` 按平台分支，Unix 大小写敏感、Windows 不敏感；`is_root_like` 同步按平台判定 | 回归测试：`covers_path_case_rules_follow_platform` / `root_like_only_for_filesystem_roots` |
| R4 | 符号链接 TOCTOU / 硬链接逃逸 | 中 | 存在路径 `canonicalize`；新建文件只 canonical 父目录；硬链接无法按路径识别 | `TARGET`：写入改用 `O_NOFOLLOW` + 打开后 fstat 复核 |
| R5 | 授权卡片 `detail` 截断 500 字符 | 中 | 视图 `clip(..., 500)`，无展开 | `TARGET`：可滚动 / 展开完整参数 |
| R6 | `permission/reply` 无连接归属校验 | 低中 | 任意已握手连接可回复任意 `requestId` | 依赖 UUID 不可猜测 + 本机单用户；`TARGET`：绑定连接与会话 |
| R7 | 授权记忆跨重启续用导致静默继承 | 低（可用性） | 已落库但默认不续用；`auth.persistGrants` 显式 opt-in 才恢复 | `FACT`（2026-11-30）；分类 TTL 仍 `OPEN` |
| R8 | 无手动撤销单条授权的入口 | 中 | `permission/list` + `permission/revoke` 已可由 CLI / RPC 撤销；视图列表未做 | `PARTIAL`：视图授权列表仍 `TARGET` |
| R9 | `get_env` 值进入模型上下文并上行 provider | 中高 | 无出站过滤 | 卡片展示变量名；`TARGET`：敏感变量名单默认拒绝 / 值脱敏 |
| R10 | MCP server 自身能力不受限 | 高 | 内核只能控制「是否调用」 | 按单工具授权 + 定义变更撤销；根治需 server 侧隔离 |
| R11 | `endpoint.json` 未显式 `0600` | 低 | 已修复：写入后显式 `0600`，不依赖父目录或 umask | `FACT`（2026-11-29） |
| R12 | 审计写入尽力而为，失败静默缺失 | 中 | 失败只 `eprintln!` | `TARGET`：失败落本地日志 + 启动自检 |
| R13 | 无并发授权限流；客户端断开仍阻塞 300s | 低 | 每个待授权请求占一个轮次 | `TARGET`：请求队列上限、断开时快速失败 |
| R14 | 工作目录 / 回收区目录未显式收紧权限 | 低中 | 按 umask | 见 05 §10，`TARGET` 统一收紧 |
| R15 | 提示注入可诱导模型发起越权工具调用 | 中 | 越权仍走门控；模型无法自批准 | 授权 UI 展示真实路径与命令；`TARGET`：来自文件内容的调用加注标记 |

---

## 14. 待补齐（`TARGET` / `OPEN`）

| 编号 | 类型 | 内容 | 来源 | 建议落点 |
|---|---|---|---|---|
| P1 | `TARGET` | 补 `gate_fs` 跨目录 / 跨会话 / 根路径不记忆的专项测试 | 本文 §12 | 13 测试策略 |
| P2 | 已完成（2026-11-26） | `covers_path` / `is_root_like` 按平台分支（Unix 大小写敏感） | R3 | permission.rs |
| P3 | `TARGET` | 原子写 + `O_NOFOLLOW` + fstat 复核，缓解 TOCTOU / 硬链接 | R4 | 07 |
| P4 | `FACT` | 授权记忆落库、opt-in 恢复、软撤销与审计 | ADR 0013 D2 | v14 已落地：`permission.rs` / `permission/*` / 05 D1 |
| P5 | `TARGET` | 授权卡片完整参数可展开查看 | R5 | 08 |
| P6 | `PARTIAL` | 授权列表与手动撤销入口 | R8 | CLI / RPC 已落地；视图列表属 P2-8，仍 `TARGET` |
| P7 | `TARGET` | 敏感环境变量默认拒绝 / 值脱敏策略 | R9 | 07 / 13 |
| P8 | `TARGET` | 「按命令前缀 / 白名单」的 exec 记忆（替代纯类别记忆） | R2 | 06 / 07 |
| P9 | `TARGET` | 审计失败本地日志通道 + 启动自检 | R12 | 05 D8 / 09 |
| P10 | `TARGET` | `permission/reply` 连接与会话归属校验 | R6 | 03 / 06 |
| P11 | `OPEN` | OS 级沙箱机制、档位与默认值（bubblewrap / Landlock / seccomp / cgroup v2） | ADR 0012 / 0004 | 13 汇总 |
| P12 | `OPEN` | 是否允许「按命令前缀」记忆及其粒度 | R2 | 13 汇总 |
| P13 | `OPEN` | 敏感环境变量名单来源（内置 / 用户配置） | R9 | 13 汇总 |
| P14 | `OPEN` | 授权请求队列上限与客户端断开的超时策略 | R13 | 13 汇总 |
| P15 | `OPEN` | 只读操作是否需要审计、以何粒度 | 05 §8.4 | 13 汇总 |
