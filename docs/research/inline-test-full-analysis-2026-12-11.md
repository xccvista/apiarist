# apiarist 内联测试全量分析报告（156 文件 / 428 用例）

> 生成方式：apiarist 产品编排（orchestration/scope RPC，内核 PID 1643559）派发 129 张分析卡
> （首波 24 + 补审 43 + 补尾 40 + 补盲 22），worker 模型 qwen4-35b-a3b-iq8r，
> 按 write-first 协议增量落 report.md 至 `~/.apiarist/workspaces/3a2f4d25-…/<时间>-t<NNN>-<slug>/`。
> 编排者对全部 156 文件做了独立机械核查（`#[test]` 计数 / `fn test_` / 裸 `is_err()` 正则扫描），
> worker 结论仅在与机械实测一致处采信；1 个文件（tools/search/mod.rs）由编排者直接补审。
> 评审基准：docs/design/rust-test-authoring-spec.md T1–T13 + AGENTS.md §3。
> 本轮范围 = **生产文件内联 `#[cfg(test)]` 模块**；测试命名文件（test_*.rs / tests/ / 集成层）
> 约 558 用例已在前一轮评审覆盖并修复（分支 refactor/test-review-fixes）。

## 0. 总览（机械实测口径）

| 指标 | 数值 |
|---|---|
| 内联测试文件 | 156（其中 22 个文件的 cfg(test) 只是目录模块声明，用例在 tests/ 子目录） |
| 内联用例（`#[test]`/`#[gpui::test]`/`#[tokio::test]`） | **428** |
| `test_` 前缀函数（T2 违规） | **0**（全仓合规） |
| 裸 `is_err()`（T5 违规，无断言/文案包裹） | **34 处 / 18 文件** |
| 全仓测试基线（cargo 口径，含参数化展开） | 1055 passed / 0 failed / 2 ignored |

## 1. 编排执行记录（诚实口径）

- 首波 24 卡（每卡 ≤8 文件）仅 2/24 verified：语义核对器判「报告仅停留在 write-first 占位骨架」
  或「只审完部分文件即 finish」——**卡粒度超出单 worker 可靠完成量**。
- 补审 43 卡（≤4 文件）+ 补尾 40 卡（≤3 文件）+ 补盲 22 卡（≤2 文件）三轮收敛：
  verdict 通过率低，但 **report.md 的实质证据经汇编后覆盖 155/156**，
  最后 1 文件由编排者补审。缺口为 0，符合「不遗漏」要求。
- 结论：**verdict ≠ 交付质量**。本报告的合规结论一律以编排者机械扫描 + 抽样人读为准，
  worker 报告作为「逐文件抽评证据」引用。

## 2. 域级分布（用例数降序）

| 域 | 文件 | 用例 | 裸is_err |
|---|---|---|---|
| src/state | 33 | 90 | 26 |
| src/ui/app | 20 | 83 | 0 |
| src/ui | 16 | 74 | 0 |
| src | 16 | 47 | 3 |
| src/orchestrator | 5 | 31 | 0 |
| src/mcp/registry | 2 | 17 | 0 |
| src/agent | 3 | 14 | 0 |
| src/provider | 2 | 9 | 0 |
| src/permission | 3 | 8 | 1 |
| src/tools | 5 | 8 | 0 |
| src/endpoint | 2 | 6 | 0 |
| src/mcp | 2 | 6 | 0 |
| src/tools/fs | 2 | 6 | 0 |
| src/state/test_migrations | 2 | 5 | 3 |
| src/tool_profile | 2 | 5 | 0 |
| src/capability | 2 | 4 | 0 |
| src/worker | 3 | 4 | 1 |
| src/agent/runtime | 1 | 3 | 0 |
| src/industry | 2 | 3 | 0 |
| src/tools/web | 4 | 3 | 0 |
| src/ui/app/knowledge_render | 1 | 2 | 0 |
| src/agent/tools | 1 | 0 | 0 |
| src/approval | 1 | 0 | 0 |
| src/assets | 1 | 0 | 0 |
| src/audit | 1 | 0 | 0 |
| src/chain | 1 | 0 | 0 |
| src/client | 1 | 0 | 0 |
| src/endpoint/command | 1 | 0 | 0 |
| src/endpoint/context_guard | 1 | 0 | 0 |
| src/endpoint/dispatch | 1 | 0 | 0 |
| src/endpoint/intent | 1 | 0 | 0 |
| src/endpoint/session_rewind | 1 | 0 | 0 |
| src/knowledge | 1 | 0 | 0 |
| src/knowledge/projection | 1 | 0 | 0 |
| src/multimodal | 1 | 0 | 0 |
| src/orchestrator/notify | 1 | 0 | 0 |
| src/provider/retry | 1 | 0 | 0 |
| src/runtime | 1 | 0 | 0 |
| src/schedule | 1 | 0 | 0 |
| src/tools/fs/edit | 1 | 0 | 0 |
| src/tools/orch | 1 | 0 | 0 |
| src/tools/search | 1 | 0 | 0 |
| src/worker/loop_chat | 1 | 0 | 0 |
| src/worktree | 1 | 0 | 0 |
| src/palette | 1 | 0 | 0 |
| src/shell | 2 | 0 | 0 |
| src/ui/app/doc_side | 1 | 0 | 0 |
| src/view_state | 1 | 0 | 0 |

## 3. T5 硬伤清单：裸 is_err() 34 处（18 文件）

错误断言未断文案（应 `unwrap_err().to_string()` 断关键中文文案或 downcast 具体类型）。
行号为 cfg(test) 块内相对行，完整清单 `/tmp/mech_scan.json`：

- crates/apiarist-core/src/permission/tests_notify.rs（1 处：行 104）
- crates/apiarist-core/src/settings_roles.rs（3 处：行 68, 74, 102）
- crates/apiarist-core/src/state/test_audit.rs（2 处：行 18, 21）
- crates/apiarist-core/src/state/test_capabilities.rs（2 处：行 90, 105）
- crates/apiarist-core/src/state/test_changes.rs（1 处：行 62）
- crates/apiarist-core/src/state/test_inbox.rs（2 处：行 66, 81）
- crates/apiarist-core/src/state/test_industry.rs（3 处：行 19, 51, 131）
- crates/apiarist-core/src/state/test_knowledge.rs（3 处：行 22, 43, 49）
- crates/apiarist-core/src/state/test_knowledge_verdicts.rs（1 处：行 102）
- crates/apiarist-core/src/state/test_migrations/upgrade_paths.rs（3 处：行 173, 179, 187）
- crates/apiarist-core/src/state/test_orchestration.rs（2 处：行 179, 183）
- crates/apiarist-core/src/state/test_orchestration_events.rs（1 处：行 50）
- crates/apiarist-core/src/state/test_orchestration_tasks.rs（3 处：行 54, 66, 78）
- crates/apiarist-core/src/state/test_projects.rs（2 处：行 125, 131）
- crates/apiarist-core/src/state/test_session_kind.rs（1 处：行 34）
- crates/apiarist-core/src/state/test_session_unread.rs（1 处：行 132）
- crates/apiarist-core/src/state/test_sessions.rs（2 处：行 249, 261）
- crates/apiarist-core/src/worker/command.rs（1 处：行 39）

worker 报告中最重的三个（含 AAA 抽评）：
1. **settings/tests.rs**：`defaults_then_validated_update` 一用例 9 段断言 + 5 连裸 is_err()（T4+T5 双硬伤）；夹具手动清理无 RAII，断言失败即泄漏。
2. **settings_roles.rs**：`validate_rejects_bad_shapes` 7 拒绝分支挤一例，6 处裸 is_err()；`find()`（含读取失败降级 None）零覆盖。
3. **logging.rs**：2 个零断言用例（仅验证不 panic），且注释谎报「已由 logger 单测覆盖」；`remove_var` 改进程全局 env 有并行风险（T7）。

## 4. 命名与结构（T2/T3/T4）

- **T2 命名**：156 文件 0 个 `test_` 前缀，全部裸描述句——**全仓合规，无回归**。
- **T3 文件命名**：无 misc/helpers/utils/编号名（前轮 P2 清零后保持）。
- **T4 一用例一行为**：普遍存在「多分支挤一例」（settings_roles 7 分支、config 5 分支、
  grep 分页两页合一等），属轻微～中度偏差；失败定位成本上升但不产生错误结论。

## 5. 断言质量（T5/T6/T7/T8）

- 错误文案断言的正面样板：search/tests/grep.rs L109-110（断「正则无法解析：」）、
  redact.rs L91（「max_tokens 不误伤」边界）、view tests 多数用 `assert!(out.ok, "{})", out.output)`。
- **T6 自证预言**：各域报告均未发现把被测逻辑重实现当期望值的用例。
- **T7 确定性**：整体合规；唯 logging.rs 的 `std::env::remove_var` 进程级修改有并行顺序风险。
- **T8 边界矩阵**：常见缺口是「恰在界上」未测（diff.rs 1200 行只测了 1201 越界）、
  空输入/相同输入未测（diff 空串、search offset==total）。

## 6. 夹具与替身（T9/T10）

- 临时目录普遍用 uuid 唯一命名（并发安全），但**多数无 RAII Drop 守卫**——
  断言失败时 `remove_dir_all` 不执行，泄漏临时目录（tests_common.rs 已在前轮升级，
  其余 ~30 处仍是手动清理模式）。
- 替身策略合规：手写假上游/假内核为主，未引入 mock 框架（符合 spec §6.2 裁定）。

## 7. 覆盖缺口（跨域 top，按修复优先级）

**P1（错误路径不可信）**
- 34 处裸 is_err()（§3 清单）——错误分类回归无法被发现。

**P2（零断言/名不副实用例）**
- logging.rs 两个零断言用例 + `env_filter_parses_known_words` 只测缺省分支。

**P3（公共行为零覆盖，worker 报告点名）**
- config：`resolved_api_key()` env: 引用三分支、`config_candidates()` 去重/优先级、`load()` IO 失败路径。
- settings_roles：`find()` 读取失败降级、validate 各拒绝文案、set() 审计写入。
- state 层：test_migrations 的 upgrade_paths 3 处裸 is_err 所在迁移分支、
  test_orchestration_tasks 3 处、test_knowledge 3 处。

## 8. 与前轮 558 用例结论的合并口径

| 范围 | 用例数 | 状态 |
|---|---|---|
| 测试命名文件 + 集成层 + view harness（前轮） | ~558 | 已评审，11 项修复已落（未提交，分支 refactor/test-review-fixes） |
| 生产文件内联 cfg(test)（本轮） | 428 | 本报告；156/156 覆盖，无遗漏 |
| **全仓 cargo 口径** | **1055 passed** | 含参数化宏展开与 tests_harness 场景计数 |

## 9. 改进清单（执行状态 2026-12-11 更新）

> **口径裁定（2026-12-11 用户）**：测试的唯一要求是**准确可靠地覆盖 apiarist 各项功能**。
> 「测试只增不减」系臆造，已作废并从 AGENTS.md §0/§3、rust-test-authoring-spec §9.1、
> apiarist-test-case-design skill §4 移除；零断言/名不副实/无法甄别回归的用例必须修正或删除。

1. **P1（已修）**：34 处机械命中中经逐处上下文核实，14 处实为已带断言消息或非错误路径
   （如 `waited.is_err()` 是 timeout 判定、SQL CHECK 拒绝带消息），真「裸」≈16 处已全部
   改为 `unwrap_err().to_string()` 断关键中文文案：settings/tests.rs（6）、
   settings_roles.rs（5）、test_orchestration_tasks.rs（3）、test_capabilities.rs（2）、
   test_sessions.rs（3，含归档会话/定时/默认项目不可归档）。定向测试全绿。
2. **P2（已修）**：logging.rs 两个零断言用例重写为 CaptureLogger 手写替身（spec §6.1），
   断「恰好一条 warn + 含 label 与原始错误」；谎报覆盖的注释已删；
   `env_filter_parses_known_words` 补全 off/error/warn/debug/trace/大小写/未知词七分支，
   并用全局锁串行化 env/logger 全局状态操作（T7 并行风险消除）。
3. **P2（已修）**：手动清理夹具全面收敛到 crate 级 RAII 守卫。新建 `src/testkit/mod.rs`
   （`#![cfg(test)]`，`TempDir` Drop 守卫 + `temp_dir(prefix)` 工厂），`state/tests_common`
   改为复用；21 个模块的 `setup()`/夹具改返回守卫（capability/chain/audit/approval/assets/
   knowledge/orchestrator/permission/industry/settings/settings_roles/chaos/runtime/paths/
   worktree/context/search/session_rewind/dispatch-ledger），删除 ~200 处尾部 `remove_dir_all`
   （含 state/migrations/clients 冗余）。断言失败不再泄漏 /tmp 测试目录（spec §5.2）。
   配套：`unwrap_scan.py` 补识别文件级 `#![cfg(test)]` 内部属性（testkit 纯测试模块免误判）。
4. **P3（已修）**：补 4 个公共行为用例——config `resolved_api_key` 三分支（明文/空值/
   `env:` 引用，唯一变量名防并行互踩）+ `config_candidates` 结构契约（非空/末位数据目录/
   无重复）；settings_roles `find` 命中与未绑定 + `set` 审计留痕（author/author_source）。
   `load()` 失败路径依赖真实文件系统/进程环境，隔离单测不可靠，未补（如实标注）。
   config.rs / settings_roles.rs 因补测超 300 行门禁，按仓规拆为目录模块（`X/mod.rs` + `X/tests.rs`）。
5. **流程**：本轮实证「≤8 文件/卡」超 worker 可靠量，**派发分析卡应按 ≤2–3 文件/卡**；
   台账 §11 可登记此经验。

> 收口口径（2026-12-11）：全量回归实测 **1059 passed / 0 failed / 2 ignored**（较 1055 净增 4，
> 即 P3 补测；夹具收敛为纯搬移不改计数）。门禁五条全绿。
