# 效率台账（mcode 吸收点 D5 最小 harness）

> 由 `scripts/efficiency_ledger.py` 从内核库只读生成：`~/.apiarist/apiarist.db`
> 任务范围：`3a2f4d25-1f90-420d-85e3-bd8f90c33530` · 固定任务集 = 下表全部任务（重跑脚本即刷新）
> 口径与未测量项见文末「口径登记」。**本表只记事实，不做收益结论**；
> 收益判定需按规格 §9.1 建「吸收前/后」两臂对照后另行登记。


| 任务 | 分类 | 终态 | 判定 | 请求数 | 输入 tokens（缓存） | 输出 tokens（思考） | 工具调用 | 工具错误 | 墙钟 |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| state 落库层弱断言整改（test_sessions + test_orchestration） | 改代码 | failed | failed | 8 | 86.5k（57.3k） | 1.2k（481） | 13 | 0 | 112s |
| state 编排重试用例 flaky 夹具整改（test_orchestration_retry） | 改代码 | cancelled | — | 15 | 96.7k（51.2k） | 4.8k（568） | 14 | 0 | 16.8min |
| integration worktree 收尾用例过长拆分（orch_worktree_commit） | 改代码 | paused | — | 0 | 0（0） | 0（0） | 0 | 0 | 15.3min |
| MC3：edit_file 匹配纯函数层（精确梯+批量逆序+行号前缀剥离重试），9 例单测锁定 | 改代码 | failed | failed | 8 | 134.3k（100.4k） | 39.5k（34.2k） | 9 | 0 | 5.0min |
| T2-DEPS：regex/globset/ignore 升为 workspace 直接依赖（零代码、零 lock 变化、交付说明登记） | 改代码 | failed | failed | 8 | 64.9k（38.9k） | 2.5k（769） | 10 | 0 | 45s |
| MC5：edit_file 工具主体——授权/读/匹配/原子写/快照/审计/文案矩阵（照 write_file 模板），不注册分发 | 改代码 | failed | failed | 8 | 124.2k（86.0k） | 1.0k（243） | 18 | 1 | 34s |
| T2-SEARCH：grep/glob 检索工具核心（regex/globset/ignore 路线 A），纯检索层 + 真实 temp 目录测试，不注册分发 | 检索 | failed | failed | 19 | 312.1k（225.3k） | 50.0k（40.3k） | 26 | 0 | 7.1min |
| MC5a：edit_file 失败文案矩阵 messages.rs（纯函数，文案逐字给定，零读取任务） | 改代码 | verified | verified | 8 | 62.3k（36.9k） | 3.5k（979） | 11 | 0 | 79s |
| MC5b：edit_file 原子写 helper atomic.rs（temp+fsync+rename+目录 fsync，自包含零读取） | 改代码 | verified | verified | 8 | 57.0k（30.7k） | 2.7k（382） | 11 | 0 | 50s |
| T3：只读工具元数据登记 defs.rs（A5/Q4 只登记不消费，零读取照抄组装卡） | 改代码 | failed | failed | 8 | 129.0k（94.2k） | 6.2k（290） | 9 | 0 | 107s |
| new_string 行号前缀对称剥离（apply 层）+ 3 例测试，零读取组装卡 | 改代码 | verified | verified | 6 | 70.0k（47.1k） | 2.4k（196） | 10 | 0 | 2.2min |
| **合计（11 任务）** | — | — | — | **96** | **1136.9k（768.0k）** | **113.8k（78.4k）** | **131** | **1** | — |

## 口径登记

- **tokens**：messages 表 assistant 行的 `usage_json`；输入 = prompt_tokens，缓存命中 = prompt_tokens_details.cached_tokens；输出 = completion_tokens，其中思考 = completion_tokens_details.reasoning_tokens（含在输出内）。
- **请求数** = 带 usage 的 assistant 消息数（一次模型调用一条）。
- **工具调用 / 错误** = role='tool' 消息数 / 其中 `tool_json.ok = false` 的行数。
- **墙钟** = tasks.updated_at − created_at（含排队与审批等待，纯执行时长未单列）。
- **未测量**：轮数（库内无独立轮次字段）、token 单价与成本、会话外主通道（非编排 worker）的用量。不报未测量的量。
- **质量门（非劣性判定）**：规格 §9.1 要求预注册 margin + 配对 bootstrap CI，MVP 阶段**未实施**——待固定任务集扩到 10–20 个且覆盖四类后再落地。
- 分类按标题关键词（改代码标志词优先，防测试模块名/依赖名误归类）：检索（grep/glob/检索）、编排（编排/orch/worktree）、其余归改代码；长会话类暂无法从标题判定，未单列。

