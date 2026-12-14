# 08 视图架构

| 项 | 内容 |
|---|---|
| 文档状态 | `FACT`（组件树、状态字段、事件流、布局常量、持久化取自 2026-11-26 源码）；`TARGET` / `OPEN` 分项标注 |
| 代码锚点 | [main.rs](/crates/apiarist-view/src/main.rs) · [shell.rs](/crates/apiarist-view/src/shell.rs) · [permission_panel.rs](/crates/apiarist-view/src/permission_panel.rs) · [view_state.rs](/crates/apiarist-view/src/view_state.rs) · [client.rs](/crates/apiarist-core/src/client.rs) |
| 本文范围 | 进程形态、模块划分、启动与事件泵、组件树、视图状态、状态流转、布局与交互、持久化、文本安全、无头测试与缺口 |
| 不在本文 | 协议方法表（03）、内核运行时（04）、授权判定（06）、工具契约（07） |

---

## 1. 形态与边界

`apiarist-view` 是 **L3 原生视图**，基于 GPUI Kit 0.9.0，编译为独立二进制：

| 约束 | 事实 | 来源 |
|---|---|---|
| 进程 | 独立进程，单主窗口 | `main()` 只 `open_window` 一次 |
| 通信 | 与 CLI 共用同一个 `EventClient` / loopback WS / JSON-RPC | `apiarist_core::client` |
| 类型隔离 | GPUI 类型不进入 `apiarist-core`；内核只认 JSON | crate 依赖方向 |
| 内核生命周期 | 启动时自动拉起 `apiarist serve`；关窗时优雅停机，失败再强杀 | `ensure_kernel` / `KernelGuard` |
| 无控制台 | Windows `windows_subsystem = "windows"`；启动失败写日志 + 弹框 | `#![cfg_attr(windows, …)]` |
| 视图权威 | 视图状态只做展示与输入；会话/消息/授权以内核为准 | 全模块 |

**不变量**：视图提交的授权裁定只是输入事件（`permission/reply`），不参与判定；视图也不缓存「已批准」状态，面板消失只依赖内核的 `permission/resolved` 或本地回复成功。

---

## 2. 模块划分

| 文件 | 行数量级 | 职责 |
|---|---|---|
| `main.rs` | ≈2900 | `ApiaristView` 实体、会话/消息状态、事件泵、发送与取消、会话视图渲染、入口与窗口几何 |
| `shell.rs` | ≈730 | 一级视图枚举、标题栏（拖动/双击/窗口按钮）、左侧 rail、占位页、布局常量 |
| `permission_panel.rs` | ≈210 | 授权请求的登记/去重/移除、窗口级卡片渲染（三档按钮） |
| `view_state.rs` | ≈315 | `view-state.json` 的编解码、几何校验、tab 裁剪与激活项回退、原子写盘 |

依赖关系：

```mermaid
flowchart LR
    MA["main.rs<br/>ApiaristView"] --> SH["shell.rs"]
    MA --> PP["permission_panel.rs"]
    MA --> VS["view_state.rs"]
    MA --> CL["apiarist-core::client<br/>EventClient / KernelEvent"]
    MA --> GP["gpui_kit"]
    SH --> GP
    PP --> GP
    VS --> CO["apiarist-core::paths"]
```

读图要点：

- 只有 `main.rs` 依赖 `apiarist-core`（客户端与数据目录）；`shell` / `permission_panel` 是纯 UI，不碰内核。
- `view_state` 只依赖 `apiarist_core::paths`，便于单测直接指定临时路径。

---

## 3. 启动流程

```mermaid
sequenceDiagram
    autonumber
    participant M as main()
    participant G as KernelGuard
    participant K as apiarist serve
    participant C as 后台连接线程
    participant V as ApiaristView

    M->>G: ensure_kernel()
    alt 没有活内核
        G->>K: 拉子进程 `apiarist serve`（无控制台）
    else 已有内核
        G-->>M: 只借用 endpoint.json，不接管生命周期
    end
    M->>C: EventClient::spawn()
    C->>K: WS 连接
    C->>K: initialize {token}
    K-->>C: 握手响应
    C-->>V: KernelEvent::Ready（入队，等视图消费）
    M->>M: view_state::load()
    M->>V: 用保存的几何建窗 → ApiaristView::new
    V->>K: session/list
    V->>K: _apiarist/model/list
    V->>K: session/load（恢复的活动会话）
    V->>K: session/profile
```

读图要点：

- `ensure_kernel` 与 `EventClient::spawn` 都在窗口创建**之前**完成；建窗后视图立即能拿到 `Ready`（事件通道无界，早到不丢）。
- 窗口几何先于内核会话列表恢复；tab 列表要等 `session/list` 回来后才裁剪应用（§8）。
- 启动失败分两路：无内核 → `fatal`（Windows 弹框 + 日志）；握手失败 → `KernelEvent::Disconnected`，界面显示红点与原因。
- 握手失败或运行中掉线不再结束后台线程：退避重连（300ms 起，5s 封顶），每次重连重新读 `endpoint.json` 以适配内核重启后的新端口 / token；首次成功发 `Ready`，后续成功发 `Reconnected`。

### 3.1 断线恢复（P2-6，`FACT`）

1. `Disconnected`：视图显示「正在重连」，丢弃旧连接的流式缓冲，保留当前页面与 tab。
2. `Reconnected`：不重载全量快照；读 `view-state.json` 的 `eventCursor`，调用 `events/since` 按页拉取可重放事件。
3. `event_recovery::apply_batch` 过滤批准事件与坏事件，把 `domain.changed` 等映射到需要刷新的页面区域，只刷新对应快照并回写游标。
4. 本地游标大于内核 `maxSeq` 视为数据目录重置，回退一次全量快照并把游标归零；事件超过 20 页时只恢复前 20 页并提示，避免长期占住 UI 任务。

---

## 4. 后台连接与事件泵

### 4.1 线程模型

| 层 | 执行模型 | 说明 |
|---|---|---|
| UI | GPUI 单线程即时模式 | 所有状态在 `ApiaristView` 实体里，`cx.notify()` 触发重绘 |
| 连接 | 独立 OS 线程 + current-thread tokio runtime | 后台线程名 `apiarist-kernel-client` |
| 交互 | 双向通道 | UI → 后台：`ClientCommand::Call`；后台 → UI：`KernelEvent` |
| 请求 | 按 `id` multiplex | 发出即登记 `pending`，响应按 id 回投；长任务不阻塞 `session/cancel` |
| 断开 | 结束循环 | `pending` 全部回 `Err(reason)`，推一条 `Disconnected` |

```mermaid
flowchart LR
    subgraph UI["GPUI 主线程"]
        V["ApiaristView"]
    end
    subgraph BG["apiarist-kernel-client 线程"]
        RT["tokio current-thread"]
        P["pending: HashMap<id, oneshot>"]
        WS["WebSocket split<br/>sink / stream"]
    end
    V -->|"cmd_tx: Call{method,params}"| RT
    RT -->|send| WS
    WS -->|"有 id → 回投"| P
    P -->|"oneshot Result"| V
    WS -->|"无 id → 通知"| V
```

### 4.2 `KernelEvent` → 视图状态

| 事件 | 视图处理 | 影响字段 |
|---|---|---|
| `Ready` | 标记连接、刷新会话与端点 | `connected`、`status`、`sessions`、`endpoints` |
| `Notification("session/update")` | 累加流式正文 / 思考 | `streaming`、`streaming_reasoning`、`gen_start` |
| `Notification("session/checks")` | 展示后台模型校验结果 | `status` |
| `Notification("permission/request")` | 登记卡片（同 id 去重） | `permissions`、`status` |
| `Notification("permission/resolved")` | 按 id 移除卡片 | `permissions` |
| `Notification("tool/update")` | 结转流式文本 + 追加工具卡片 | `messages`、`streaming`、`status` |
| `Disconnected` | 显示断线原因 | `connected`、`status` |

> 事件泵本身**不发起**任何请求；所有主动拉取（`session/list`、`session/load` 等）由具体交互或 `Ready` 回调触发，避免事件循环里做隐式 IO。

---

## 5. 组件树

```mermaid
flowchart TB
    Root["ApiaristView::render<br/>flex-col · size_full"]
    Root --> TB["shell::titlebar<br/>高 44"]
    Root --> PP["permission_panel::render<br/>窗口级，零高度空层"]
    Root --> Row["flex-row · flex-1"]
    Row --> Rail["shell::rail<br/>宽 68"]
    Row --> Body["body"]

    Body -->|"view == Sessions"| SV["render_sessions"]
    Body -->|"其它视图"| PH["shell::placeholder<br/>标题 + 后续批次说明"]

    subgraph SESS["会话视图（左 / 右 / 检查器）"]
        SV --> L["左栏 宽 292"]
        SV --> R["右栏 flex-1"]
        SV --> I["检查器 宽 328<br/>仅视口 ≥1100"]
        L --> L1["＋ 新建会话"]
        L --> L2["搜索 Input"]
        L --> L3["筛选 chips：全部/待确认/进行中/空闲"]
        L --> L4["会话滚动列表<br/>阶段分组标题 + 行 + 删除"]
        L --> L5["底部计数：n / m 个会话"]
        R --> R1["会话头：标题 / 模型 / 状态 / 删除"]
        R --> R2["消息滚动区<br/>思考块 + 气泡 + 复制"]
        R --> R3["选区提示条（有选区才出现）"]
        R --> R4["输入区：配置 chips + Input + 停止/发送"]
        R --> R5["SelectionProbe<br/>paint 阶段读选区"]
    end
```

读图要点：

- 授权面板在 `row` **之外**、标题栏之下，因此滚动消息、切换会话都不会把它带走。
- 检查器是 `row` 的第三个子项，不进入右栏内部；窄屏时直接不渲染（不是隐藏占位）。
- 思考块、正文、流式思考、流式正文是**四个独立可选区**，文档顺序编号保证跨区复制的拼接顺序稳定。

---

## 6. 布局常量与响应式

| 常量 | 值 | 用途 |
|---|---|---|
| `TITLEBAR_H` | 44 px | 自绘标题栏 |
| `RAIL_W` | 68 px | 一级视图 rail |
| `SESSION_COL_W` | 292 px | 会话列 |
| `INSPECTOR_W` | 328 px | 检查器 |
| `INSPECTOR_MIN_W` | 1100 px | 低于此宽度收起检查器 |
| 消息气泡 `max_w` | 760 px | 正文与思考块 |
| 输入区 | 自适应 | 配置 chips 可换行；按钮右对齐 |
| 默认窗口 | 1180 × 760 | 无有效保存几何时居中 |
| 窗口下限 | 640 × 400 | 小于此值视为损坏几何，不应用 |

响应式只有一条规则：`viewport_w >= 1100` 显示检查器。`viewport_w` 由 `observe_window_bounds` 在每次窗口尺寸变化时更新；只在**可见性翻转**时 `cx.notify()`，避免拖动窗口时每帧重绘整棵树。

**高度约束**：右栏与消息区都设置 `min_h(px(0.))`，否则长消息会把输入区顶出窗口（GPUI flex 的默认最小高度会撑开）。

---

## 7. 视图状态模型

`ApiaristView` 的字段按职责分五组：

### 7.1 内核镜像（只读，以内核为准）

| 字段 | 类型 | 来源 | 说明 |
|---|---|---|---|
| `sessions` | `Vec<SessionItem>` | `session/list` | 含 id、名称、模型、状态、消息数、工作目录 |
| `messages` | `Vec<MessageItem>` | `session/load` + 本地乐观消息 | `key` 稳定（`db-{id}` / `local-{n}`） |
| `endpoints` | `Vec<EndpointLite>` | `_apiarist/model/list` | 底部模型切换 |
| `current_endpoint` / `current_model` | `String` | 会话或端点 | 可能处于「未配置」空串状态 |
| `working_dir` | `String` | `session/load` / `session/list` | 顶栏/检查器展示 |
| `profile_label` / `effort_effective` | `String` / `Option<String>` | `session/profile` | 实际生效的档位与思考强度 |
| `permissions` | `Vec<PermissionItem>` | `permission/request` | 待裁定请求，窗口级 |

### 7.2 连接与提示

| 字段 | 说明 |
|---|---|
| `connected` | 握手成功且未断开 |
| `status` | 主状态行（生成速度、工具执行、错误） |
| `notice` / `notice_seq` | 短时提示（如「已复制」）与定时器代号 |

### 7.3 当前轮次

| 字段 | 说明 |
|---|---|
| `busy` | 有 `session/prompt` 在途 |
| `streaming` / `streaming_reasoning` | 流式正文 / 思考；`Some("")` 表示本轮已开始但尚无内容 |
| `gen_start` | 首个 delta 的时刻，用于字/秒 |
| `pending_send` | 插话队列（最多一条） |

### 7.4 界面本地态（不写内核）

| 字段 | 说明 |
|---|---|
| `view` | 当前一级视图；仅内存，可通过 `APIARIST_VIEW_START` 指定 |
| `viewport_w` | 窗口逻辑宽度，决定检查器可见性 |
| `session_filter` | 全部 / 待确认 / 进行中 / 空闲 |
| `drafts` | 每会话未发送草稿（仅内存） |
| `msg_scroll` | 消息滚动句柄（新内容自动滚底） |
| `text_handles` / `live_text_keys` | 可选中文本句柄，按稳定 key 复用与回收 |
| `selection` | 窗口级选区快照（探针在 paint 阶段回填） |
| `local_seq` | 乐观消息的本地 key 序号 |

### 7.5 打开项与持久化

| 字段 | 说明 |
|---|---|
| `tabs` | 会话 id 列表（最近激活优先） |
| `pending_view_state` | 启动时读到、尚未与内核对齐的视图态 |
| `view_state_applied` | 是否已完成首次对齐（未对齐不写盘） |
| `window_rect` | 最近一次有效窗口几何 |

> `tabs` 当前**没有可见 tab 条**：它只用于启动恢复活动会话与持久化（§8）。多会话切换走左侧会话列。

---

## 8. 视图态持久化

文件：`<data_dir>/view-state.json`（与内核共用数据目录，见 05 §2）。

### 8.1 内容与校验

| 字段 | 校验 |
|---|---|
| `version` | 必须等于 `1`；不认识的版本整份忽略（可重建，不迁移） |
| `tabs` | 只保留非空字符串、去重、保序 |
| `active` | 必须在 `tabs` 中，否则回退第一个 |
| `window` | 宽高必须在 `[640, 400] … [16384, 16384]`；位置夹回虚拟桌面（12000 × 8000），左上至少留 120 px 可见 |

任何一项不合法只影响该项：坏窗口 → 用默认窗口；坏 tab → 忽略该项；整份 JSON 坏了 → 全用默认，不阻塞启动。

### 8.2 写入时机

| 时机 | 写入内容 |
|---|---|
| 窗口移动 / 缩放 | 新几何 + 当前（或上次）tabs |
| 切换 / 新建 / 删除会话 | tabs + active |
| 视图释放（关窗） | 再写一次，补上最后一次未触发的几何 |
| 首次会话列表为空且启动态有失效引用 | 清洗后的 tabs + 几何 |

**对齐前保护（`FACT`）**：`view_state_applied == false` 时写盘只用「上次读到的 tabs + 当前几何」，绝不用启动瞬间的空 tabs 覆盖上次状态。这样即使内核不可达，窗口几何也能保留。

### 8.3 写入方式

- 同目录 `view-state.json.tmp.<pid>` → `rename` 原子替换。
- 失败只 `eprintln!`，不影响界面。
- 不写会话内容、不写消息、不写授权状态。

---

## 9. 状态流转

### 9.1 一轮对话

```mermaid
sequenceDiagram
    autonumber
    participant U as 用户
    participant V as ApiaristView
    participant K as 内核

    U->>V: Enter / 点「发送」
    V->>V: 非命令 → 乐观插入 user 气泡<br/>streaming = Some(""); busy = true
    V->>K: session/prompt
    loop 流式
        K-->>V: session/update {text | reasoning}
        V->>V: 追加 streaming / streaming_reasoning<br/>滚底 + 更新字/秒
    end
    K-->>V: tool/update {phase:"start"}
    V->>V: 流式文本结转成 assistant 消息<br/>追加工具卡片（参数截 600 字）
    K-->>V: permission/request
    V->>V: 面板显示；选中会话 phase = NeedsInput
    U->>V: 本会话允许 / 允许一次 / 拒绝
    V->>K: permission/reply
    K-->>V: tool/update {phase:"result"}
    V->>V: 工具卡片更新（输出截 800 字）
    K-->>V: 响应 {stopReason, chars, reasoningChars, toolRounds}
    V->>V: 流式文本转正式消息<br/>busy = false；刷新会话列表
    V->>K: （若 pending_send）session/prompt 下一轮
```

要点：

- **乐观消息**：用户消息先插界面，内核随后落库；命令（`/` 开头）不插，因为内核不落命令。
- **流式结转**：`tool/update` 或轮次结束都会把当前流式文本转成正式 `MessageItem`，避免多段输出挤在同一个气泡。
- **插话**：`busy` 时点发送 → `pending_send` + `session/cancel`；当前轮收尾后自动发下一轮，仅当仍选中同一会话。
- **停止**：`session/cancel`；已流出的部分文本仍转正式消息并保留。

### 9.2 会话切换

```mermaid
flowchart LR
    A["点击会话"] --> B["stash_current_draft<br/>当前输入存入 drafts"]
    B --> C["selected = 新 id<br/>清空 messages / streaming / pending_send"]
    C --> D["touch_tab<br/>tabs 置顶 + 落盘"]
    D --> E["session/load<br/>拉历史消息"]
    E --> F["restore_draft<br/>恢复目标会话草稿"]
    E --> G["session/profile<br/>与 load 并行，拉实际档位与思考强度"]
```

- 切走前 `stash_current_draft`，回来后 `restore_draft`；空草稿会被移除。
- 删除当前会话后清空输入框，避免残留文字误发到自动选中的另一个会话。

### 9.3 会话阶段推导

| 阶段 | 条件 | 用途 |
|---|---|---|
| `NeedsInput` | 选中会话 && `permissions` 非空 | 最优先，rail 徽标 |
| `Working` | 选中会话 && `busy` | 生成中 |
| `Idle` | 其余 | 空闲 |

阶段**只由视图内存态推导**：内核 `status` 只有 `active` / `ended`，表达不了「正在生成」与「等待裁定」。同一时刻只有选中会话可能处于前两阶段。

筛选与搜索是纯函数：`visible_session_groups` 先按名称/模型/工作目录/id 做大小写不敏感匹配，再按筛选裁剪，最后按 `NeedsInput → Working → Idle` 分组；组内保持内核返回的更新时间倒序。

---

## 10. 渲染与交互细节

### 10.1 标题栏

- 自绘，高 44 px；Wayland 下没有系统标题栏，拖动必须由应用发起。
- **拖动**：`mouse_down` 只记「按下」，`mouse_move` 首次移动才 `start_window_move()`。按下即拖动会让 Wayland 立刻进入 grab，第二次按下收不到，双击最大化失效。
- **双击**：`click_count == 2` → `zoom_window()`（最大化 / 还原）。
- **窗口按钮**：最小化 / 最大化或还原 / 关闭；按钮自身 `stop_propagation`，避免触发标题栏拖动。
- 右侧状态文字最多单行省略；`notice` 与 `status` 分列，互不覆盖。

### 10.2 消息区

| 元素 | 行为 |
|---|---|
| 思考块 | 默认折叠；标题显示字数；点击按稳定 `key` 切换 |
| 正文气泡 | 用户右对齐浅蓝，助手左对齐灰；工具结果使用更小的字号与蓝底 |
| 工具卡片 | `▶ 调用工具 X` + 参数（截 600 字）；结果 `✔/✘` + 输出（截 800 字） |
| 复制 | 每条消息有「复制」，复制 `raw_content`（工具消息界面只显示 800 字预览，复制给全文） |
| 流式 | 思考与正文各一个气泡，末尾显示 `▍` 光标 |
| 自动滚底 | 新 delta / 新工具卡片 / 载入完成时 `scroll_to_bottom()` |

### 10.3 文本选择与复制

GPUI 的精确选区投影只在 **paint** 阶段写入，而 `render` 在 paint 之前。为此：

1. `SelectionProbe` 挂在消息区**之后**，在 paint 末尾读一次窗口级选区，写入 `SelectionState`。
2. 提示条读的是探针上一帧的快照（`selected_chars`），不是 render 阶段的实时值。
3. `Ctrl/Cmd + C` 由 `intercept_keystrokes` 在 action 分发**之前**拦截：
   - 有窗口级选区 → 写剪贴板 + `stop_propagation`（即使焦点在输入框也能复制消息）；
   - 无选区 → 放行给输入框。
4. 每个可选区用稳定 `key` 复用 `TextSelectionHandle`，并给出 `document_order`，保证跨消息复制按「先上后下」拼接。
5. 本帧未出现的句柄在渲染末尾回收，避免切换会话后句柄只增不减。

### 10.4 输入区

| 元素 | 行为 |
|---|---|
| 模型 chip | 点击循环当前端点的模型清单，调 `set_config_option` |
| 思考 chip | 循环「默认 / 低 / 中 / 高」；之后重新拉 `session/profile`，显示**实际生效值**，与所选不一致时标注「低 → 低」式差异 |
| 温度 chip | 循环「默认 / 0.3 / 0.7 / 1.0」 |
| 命令提示 | 静态列出 `/new /workspace /compact /clear /model /temperature /effort /help` |
| 发送 / 插话 | `busy` 时按钮文字变「插话」，并额外显示「停止」 |
| 可发送条件 | `connected && selected.is_some()` |

> 显示实际生效值而不是用户原始选择，是**正确性要求**：档位可能把「默认」注入为 `low`、把非法取值归一化，界面继续显示原选择等于在骗用户。

### 10.5 检查器

只读字段：会话 id（前 8 位）、模型、工作目录（只留尾部 34 字符）、消息数、状态。资产 / 改动 / 授权 / 能力面板属后续批次（`TARGET`）。

---

## 11. 文本安全与上限

模型与工具产出全部视为不可信文本，渲染前统一净化：

| 函数 | 处理 |
|---|---|
| `safe_text` | 剥离 CSI 转义序列（`ESC [` … 终止字节）、`\r`、零宽字符 `U+200B–200F`、双向控制符 `U+202A–202E` |
| `clip` | `safe_text` 后截断到 N 字符，追加「…（预览已截断）」 |
| `tail` | 路径只留尾部 N 字符，避免长前缀挤占 |
| 工具预览 | 模型拿到完整结果（最多 24000 字符）；视图只显示 800 字符预览，复制给全文 |

所有展示都是 GPUI 原生文本控件，不解析 HTML / Markdown / URI，不存在自动打开链接或附件的路径。授权卡片的 `detail` 另有 500 字符上限（06 §9.2）。

---

## 12. 无头测试与调试钩子

### 12.1 空闲可测点

| 模块 | 测试 | 覆盖 |
|---|---|---|
| `view_state` | 10 个 `#[test]` | 解析 / 版本拒绝 / 去重 / 坏窗口降级 / tab 裁剪 / 激活回退 / 几何夹取 / 原子写回环 |
| `permission_panel` | 3 个 `#[test]` | 同 id 去重（就地更新）/ resolved 精确移除 / 缺字段容错 |
| `shell` | 5 个 `#[test]` + 3 个 `#[gpui::test]` | rail 分组顺序 / 每个视图有 label+glyph+key / 1100 断点 / 短 id / key 往返 / 点击切换 / 设置置底 / 待确认徽标 |
| `main` | 4 个 `#[test]` | 阶段分组顺序 / 筛选 / 搜索匹配 / 无匹配空组 |

### 12.2 调试钩子

| 钩子 | 作用 |
|---|---|
| `debug_selector(...)` | 给关键元素稳定选择器（`rail-*`、`view-*`、`session-*`、`session-filter-*`、`apiarist-session-scroll` 等），供 `debug_bounds` 与截图测试定位 |
| `APIARIST_VIEW_START` | 启动时直接进入指定一级视图（如 `industry`），用于逐页截图 |
| `Ctrl+Alt+I`（仅 debug） | 切换 GPUI 元素检查器 |
| `logs/view-startup.log` | GUI 无控制台时的启动失败日志 |

> 无头 UI 测试需要 `gpui_kit::TestSupportExt` 的 `test_support()` 与 `debug_selector` 配合；纯逻辑测试不依赖窗口，优先把可推导逻辑抽成纯函数（如 `visible_session_groups`）。

---

## 13. 已知缺口（`TARGET` / `OPEN`）

| 编号 | 类型 | 内容 | 影响 |
|---|---|---|---|
| V1 | `PARTIAL` | 非会话视图已落地 8 页（编排 / 资产 / 知识 / 行业 / 收件箱 / 审计 / 能力 / 设置）；模型页仍缺 | 非会话页已接真实账本；模型页仍是缺口 |
| V2 | `TARGET` | 无连接重连 | `Disconnected` 后界面保持断线，恢复需重启视图 |
| V3 | `TARGET` | 授权卡片 `detail` 截断 500 字符且无展开 | 长 MCP 参数可能未被看全（06 R5） |
| V4 | `FACT` | 草稿随会话落库（v15 `session_drafts`） | 视图经 `draft/list` / `draft/set` 读写，内核重启 / 重连后恢复；关窗不再丢（FR-SESS-19） |
| V5 | `TARGET` | `tabs` 无可见 tab 条 | 只能从左侧会话列切换；持久化字段暂无对应 UI |
| V6 | `TARGET` | 检查器只有 5 个只读字段 | 资产 / 改动 / 授权 / 能力面板缺失 |
| V7 | `TARGET` | 无消息内搜索 / 定位 | 长会话只能滚动 |
| V8 | `TARGET` | 无多窗口 | 授权面板按「主窗口独占」设计，但当前只开一个窗口 |
| V9 | `OPEN` | 多窗口时的授权面板归属与「请到主窗口处理」提示 | ADR 0014 D6 已有方向，未实现 |
| V10 | `OPEN` | 视图侧渲染性能（长会话、超长单条消息） | 无实测基线 |
| V11 | `PARTIAL` | 无头 UI 测试基座（`ui/tests_harness`）+ selector 契约表（`ui/test_selectors`）+ JSON 场景驱动（`tests/ui/scenarios/`，模型可读写的观测/点击脚本）；rail / 占位页 / 选区复制 / 会话发送 / 流式 / 授权已有真实视图用例 | 删除会话与二级视图交互仍缺自动化；像素 golden 与真窗口（AT-SPI）层未启动 |
