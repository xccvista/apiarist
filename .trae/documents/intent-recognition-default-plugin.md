# 意图识别作为默认开启的第一方能力

## Context

当前 `run_prompt` 对用户输入是**零处理透传**：系统提示词只有一句（[context.rs#L15-16](/crates/apiarist-core/src/context.rs#L15-L16)），没有任何意图判定、边界界定或澄清通道。项目内已有厚实的意图识别调研（[intent-recognition-mcp-research.md](../../industry/hamburger/doc/intent-recognition-mcp-research.md)、5W2H 意图推导、大小模型 A/B 盲测物料），但**一行都没接进内核**。

目标：把「先用当前会话模型自主做一次意图识别，再把结论注入主轮上下文」做成第一方能力，**默认开启**、**可查看可关闭**、**失败不阻断**。

三条不可越线（已核实的既有约束）：

1. **意图结果只作上下文，不参与判定** — [knowledge-projection-and-assets.md#L265](/docs/research/knowledge-projection-and-assets.md#L265)「内核不用 hint 做判定」。一期不参与授权、工具子集裁剪、skill 自动激活。
2. **插件不得获得写句柄 / 声明 ≠ 授权** — [plugin-and-capability-boundary.md#L225](/docs/plugin-and-capability-boundary.md#L225)。
3. **能力文本必须可查看可修改** — 提示词与意图词表文件化，不做黑箱。

---

## 待你裁定（3 项，影响工作量）

| # | 决策 | 我的推荐 | 理由 |
|---|---|---|---|
| **Q1** | 触发面 | **A1：会话首轮 + 上次 `/compact` 之后才调模型；其余轮 L0 短路** | 调研实测本地模型单次调用 **10–90s**。每轮串行前置等于每轮加一分钟左右，交互不可用；而意图结果一期无判定权，不值这个延迟 |
| **Q2** | 判为 `NONE`（低置信/拒识）时是否自动向用户追问 | **一期不追问，只注入「意图未定」提示** | 结构化澄清通道（`ask_user` 工具）还不存在；正文里问一句会直接结束本轮，体验更差。追问留到 `ask_user` 落地后 |
| **Q3** | 是否为「第一方能力默认启用」补 ADR | **补一条 ADR** | 现存的唯一依据是 [builtin_skill.rs#L8-10](/crates/apiarist-core/src/capability/builtin_skill.rs#L8-L10) 的注释级豁免（把 FR-CAP-13 限定为只约束第三方）。第二个默认启用能力出现，该正式成文 |

---

## 实施方案

### 1. 新模块 `crates/apiarist-core/src/endpoint/intent.rs`（<300 行）

放 `endpoint/` 不放 `capability/`：需要 `app.models` / endpoint / api_key / 取消语义，全在 `endpoint::App`；且 [assemble.rs#L17-36](/crates/apiarist-core/src/capability/assemble.rs#L17-L36) 对 `kind=="skill"` 必 `push_command`，放 capability 侧会凭空挂出一个 `/intent` 污染命令面板。

职责（对外只一个入口）：

```rust
pub(crate) async fn compose_turn_system(
    app: &Arc<App>, session_id: &str, text: &str,
    extra: Option<String>,                       // 技能注入用的 system_extra
    out_tx: &mpsc::UnboundedSender<Value>,
    cancel_rx: &mut watch::Receiver<bool>,
) -> String;
```

内部四步，全部在新文件内完成：

1. **开关位**：`store.list_capabilities` 读 intent 能力的 `enabled`（复用装配门 [assemble.rs#L12-16](/crates/apiarist-core/src/capability/assemble.rs#L12-L16) 的同一判定）。关掉即整条路径 no-op。
2. **L0 确定性短路**（谓词纯函数，零模型调用）：续作类原话（`继续` / `都做` / `按建议处理`）、超短文本、纯命令式短指令 → 直接跳过，**不调模型也不注入**。`/compact` 后的判定**查最近一条 `kind=="summary"` 消息**，不要用 `message_count`（`/compact` 走 `prompt.rs:67-68` 直接 return，计数不刷新）。
3. **模型调用**：照 [worker/complete.rs](/crates/apiarist-core/src/worker/complete.rs) 的形状（`temperature 0.2`、`reasoning_effort None`、`tools None`、`profile Generic`），但**两处必须改**：
   - `tokio::select!` 接 `cancel_rx` —— 抄 `complete.rs` 会造出**取消黑洞**：最长 120s 内「停止」按钮无效；
   - 调用前先 `out_tx` 播一条进度 delta，否则界面在这段等待里毫无反馈。
   独立超时建议 **20s**（远小于 `UPSTREAM_TIMEOUT_SECS=120`）；文案沿用 `provider/stream.rs` 已有的「上游超时 / 响应流中断 / 未正常结束」三分法，**不要把超时写成通用流中断**。
4. **严格 JSON 解析**：新写 `parse_intent()`，骨架直接照抄 [worker/parse.rs::parse_verdict](/crates/apiarist-core/src/worker/parse.rs#L47-L78)（大括号切片 + 缺字段/枚举外值/空串一律 `Err`）。协议：

```json
{"intent":"coding-task|explain|file-op|run-cmd|scope|chat|NONE",
 "confidence":0.0-1.0, "reason":"不超过 60 字"}
```

### 2. 类型护栏（一期最重要的架构约束）

`IntentOutcome` 字段全部私有，对外**只**暴露 `as_context_note() -> Option<String>`。这样后续谁想拿 `intent` 去裁工具子集或改授权，编译期就断掉 —— 「不参与判定」不能只靠文档。

注入格式（接在 `prompt.rs#L200-206`（旧稿；[模块入口](../../crates/apiarist-core/src/endpoint/prompt/mod.rs)） 现有拼装链末端，不落库、不进 `runs`）：

```
【本轮意图判定（仅参考，不作为授权或工具选择依据）】
coding-task（置信 0.83）：用户要求实现具体改动，需先定位现有实现。
```

### 3. 文本资产文件化（可查可改，不是黑箱）

`<data_dir>/intent/PROMPT.md` —— 意图判定提示词 + 封闭词表，**读文件优先、编译期常量兜底**，完全照 [builtin_skill.rs](/crates/apiarist-core/src/capability/builtin_skill.rs) 的 `ORCH_SKILL_MD` 范式。用户改一字即生效，无需重编。

### 4. 能力位与默认启用

`capability/intent.rs` 里 `ensure_intent_capability(store)`（或直接在 `endpoint/intent.rs`），逐条仿 [builtin_skill.rs#L87-113](/crates/apiarist-core/src/capability/builtin_skill.rs#L87-L113)：register + `set_capability_enabled(.., true)`，注册**幂等**。

字段取值受 CHECK 约束（[schema_migrations_v11_v16.rs#L87-L111](/crates/apiarist-core/src/state/schema_migrations_v11_v16.rs#L87-L111)）：`kind='plugin'`（**不能是 `skill`**，否则白挂一个斜杠命令）、`scope='builtin'`、`source='builtin'`、`enabled=1`。调用点接在 `server.rs#L101`（旧稿；[模块入口](../../crates/apiarist-core/src/server/mod.rs)） `ensure_orch_capability` 旁。

### 5. `prompt.rs` 腾行（硬约束）

`prompt.rs`（旧稿；[模块入口](../../crates/apiarist-core/src/endpoint/prompt/mod.rs)） 现在 **299 行**，门禁 `<300` 等于零余量。把 L200-206 的 system 拼装连同意图调用整体抽进 `compose_turn_system`，`prompt.rs` 净剩约 293 行。

### 6. 可见 / 可关入口（全部复用既有，不新增 RPC）

- 开关：`capability/list` / `capability/get` / `capability/enable`（[dispatch/capability.rs](../../crates/apiarist-core/src/endpoint/dispatch/capability.rs)）+ 能力中心页，均已存在。
- 投影：`record_system_note(kind="system")` 落一条「意图：X（置信 0.83）｜理由…」。⚠️ **禁用 `kind="plan"`** —— [sessions_plan.rs#L1-6](/crates/apiarist-core/src/state/sessions_plan.rs#L1-L6) 说明 plan 卡由读路径投影、不占消息表，写它会盖掉任务卡。
- 审计：新增 action `intent.recognize`（追加式，不改既有 schema）。
- 一期**不**往 `apiarist.toml` 加配置项（无对应 config RPC，纯增构建面）。

### 7. 降级语义

超时 / 流内错误 / 空文本 / `Done` 前截断 → 一律返回 `None`、`ignore_with_log("意图识别失败，本轮跳过注入")`，**绝不 `Err` 冒到主轮**。主轮永远不因意图旁路失败而中断。

---

## 验收

### 新增测试（`endpoint/intent_tests.rs`，在 `endpoint/mod.rs` 按 `#[cfg(test)] mod intent_tests;` 注册）

零网络纯单测：
- `parse_intent`：缺字段 / 枚举外值 / 大括号噪声 / 空串 → 全部 `is_err`
- L0 谓词：续作原话、超短文本、纯命令式 → 跳过；首轮 / compact 后 → 进入
- **等值回归**：`compose_turn_system(intent 关闭态)` 输出与原 `prompt.rs` L200-206 **逐字节相等**（防止抽行顺手改变行为）
- `ensure_intent_capability` 幂等，且二次调用后 `enabled` 仍为 1

假 `mpsc` 流（照 `/crates/apiarist-core/src/endpoint/prompt_round_tests.rs`（历史文件，未随附） 的 `run_round` 基座）：
- 超时 / 流内 `Err` / 空文本 / `Done` 前截断 → 全部降级 `None`
- **取消生效**：置 `cancel_rx=true` 后必须在超时前返回（专测取消黑洞）
- **判定不受影响**：同一输入下 intent 开/关两条路径，喂给模型的 `tools` 数组与工具调用行为完全一致

既有 401 基线：无测试字面量构造 `ChatRequest` / `AppConfig`；`state/test_capabilities.rs` 走内存库不经 `server.rs`，不牵动。只需复核 `capability/tests` 里对 assemble commands 的全量断言（新增了 builtin plugin 行）。

### 门禁五条全绿

```bash
cargo test --workspace                                  # 401 → 401+N
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
bash scripts/check_rs_lines.sh                          # prompt.rs 必须 ≤299
python3 scripts/unwrap_scan.py --gate                   # 生产 panic 点 0
```

### 手动端到端

起内核 → `capability/list` 确认 intent 能力 `enabled=1` 且出现在能力中心页 → 发一条首句中文 → 观察会话流出现意图投影、日志有 `intent.recognize` 审计 → 发一条「继续」确认 L0 短路（无额外模型调用、无投影）→ `capability/enable` 关掉后首轮也不再调用。

---

## 主要风险

1. **默认开启 + 提示词可改 = 全局隐面**：`PROMPT.md` 改一字影响所有会话与 provider token 预算。缓解：文件头部写明「本文件影响每一轮的首次调用」+ 等值回归测试锁死「关闭态与原行为逐字节一致」。
2. **取消黑洞**：意图旁路必须自己接 `cancel_rx` 并先播进度，否则「停止」按钮在最坏 120s 内失效。已列为必测用例。

## 不做什么（一期）

不引入任何分类模型 / 向量检索（调研已结论：4 工具量级远低于收益阈值，且本地模型闭集判定已是天花板）；不做 `ask_user` 澄清通道；不做 triggers 自动激活；不碰授权与工具子集。
