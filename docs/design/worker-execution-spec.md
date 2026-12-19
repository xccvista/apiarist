# worker 执行 spec

状态：`USER` 裁定（2026-12-08）
落地位置：`EXEC_SYSTEM_BASE`（`crates/apiarist-core/src/worker/prompts.rs`），经 `exec_system` 进每轮重建的 system
关联：[ADR 0020](../decisions/0020-agent-execution-api.md) D2/D3/D5、[任务粒度 spec](orch-task-granularity-spec.md)

## 1. 这份 spec 管什么

worker 是无人值守的执行者：没有人看着它、没有审批卡会弹给用户、跑完就关会话。它能出的最坏的错不是「没做完」，而是**「谎报做完了」**——那会让编排者基于假事实继续往下派。

所以这份 spec 只关心三件事：**怎么落盘、做不完怎么说、什么绝对不做**。

## 2. 规则

### 2.1 边做边落盘

每完成一处就写一次盘，不要攒到最后一次性交付。

理由是 worker 的输出**可能被长度上限截断**。攒着的结果是截断发生时前面的工作全部作废——模型记得自己写过什么，但盘上没有。

### 2.2 做不完就诚实收尾

明确写出三段：

```
已完成：…
未完成：…
下一步：…
```

**绝不把没做完的说成做完了，也绝不为了收尾而编造结果。**

这一条是整份 spec 的重点。核对器（`build_verify_messages`）看的是交付正文与落盘清单，正文谎报完成时它会去核对一个不存在的产物；而编造出来的「完成」会顺着 pipeline 的 `deps` 传给下游，下游拿着假输入继续做。

### 2.3 交付正文的固定结构

- 先说做了什么，再说怎么验证的；
- 产物用代码块或文件清单列出，不要只描述；
- 最后一行是 `CLAIM: <一句话>`——内核从这一行抽完成声明（`split_claim`），下游任务读的就是它。**CLAIM 与实际产物不一致时，以内核的落盘证据为准，但编排者会看到不一致。**

### 2.4 绝对不做的事

| 禁止 | 理由 |
|---|---|
| `git commit` | 提交由内核在 worktree 隔离下记账（ADR 0019），worker 自己提交会让账本对不上 |
| `git merge` | 合并回主线是**人工批准事件**（ADR 0019 D6） |
| `worktree_request_merge` | 同上；工具面已禁用（`WORKER_TOOL_DENY`），提示词里再拦一道是防它硬调工具名 |
| `orch_create` | DAG 由编排者创建与调度（决策 2）；worker 递归建编排会让任务图失控 |

前两条是提示词约束，后两条是工具面的硬拦截（被拦的调用零审计）。**两层都要有**：只在工具面拦，模型会反复试；只在提示词里说，硬调就漏过去了。

## 3. 为什么不做成 skill

worker 的执行要求走 `EXEC_SYSTEM_BASE` 而不是内置 skill，因为它**必须每轮都在场**，且用户不该能关掉它——「不许谎报完成」不是一条可配置的偏好。

派发侧的任务粒度不同：那是编排者的方法论，写进内置编排 skill 的正文（模型按需读），用户可改。

## 4. 与内核判定的关系

提示词是**软约束**，内核另有三条硬判定（ADR 0020 D2）：空响应、停摆、循环输出。三者都不判「做得好不好」——内核只保证 worker 不会无限空转，交付质量由核对器与人工把关。

## 5. 轮次预算、空正文收尾与核对输入（2026-12-19）

- **轮次预算**（`worker/loop_chat/limits.rs::round_budget`）：
  - JSON 对象卡：`min(500, 8 + files_allow 项数 + selfcheck 项数)`；
  - 非 JSON 纯文本：`min(500, 8 + min(16, floor(chars / 200)))`，即每 200 字符加 1 轮，纯文本至多 24 轮，不足 200 字符仍为 8 轮；空白、JSON 非对象或字段类型不符回退 8 轮。
  - `CONTRIBUTING` 允许把 `card.md` 文本直接放进非 JSON 描述，不再一律按 8 轮耗尽。
- **空最终正文的收尾摘要**（`worker/loop_chat/mod.rs`）：交付文件已落盘、最终正文为空且 `last_stop != cancelled` 时，追加一条要求「不要调用工具、直接输出摘要与 CLAIM」的 user 消息，再运行至多 1 轮；该轮通过 `TurnPolicy.tools_enabled = false` 不向模型发送任何工具定义。续写成功则并入正文、usage 与 stop_reason；失败只记录 `warn` 并保留已交付文件，随后仍按空交付分类判定。
- **核对输入与口径**（`worker/loop_chat/tool_run.rs`、`worker/verify_input.rs`、`worktree/commit.rs`、`worker/prompts.rs`）：`delivered_files` 每文件摘录前 10000 字符；`FILE_HEAD_BUDGET` 与 worktree `HEAD_CHARS` 同为 10000，避免长文件改动落在核对器盲区。核对器 system 提示明确：完成声明由内核从最终正文提取（优先 `CLAIM:` 行，缺失时取正文前 200 字符、换行折为空格），`model_output` 已剥离 `CLAIM:` 行；不得仅因缺少 `CLAIM:` 字样判 fail，也不得在正文摘录之外臆测未展示内容。