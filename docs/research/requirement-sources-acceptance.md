# O21 需求来源内核验收

2026-12-18 · refactor/O21-intake · [ADR 0029](../decisions/0029-requirement-sources.md) · [基线](knowledge-inbox-contract.md)

## 开工用例清单

| 卡 | 动作与期望 |
|---|---|
| A1 | 中文边界、越界、空片段、同范围重选、不同重叠范围、忽略恢复、重启保留身份 |
| A2 | 跨项目、非用户、非主会话、修订不符、失权或原文消失后列表和重试不得泄露 |
| B1 | 同键重放、异载荷拒绝、并发不同目标只成功一次，过期或外项目目标不写 |
| B2 | 关联仅生成待核对提议，可移除，正式需求链与知识版本不动 |
| 升级 | 旧库备份可读，无自动收录，失败不推进版本 |

## 线协议与复验

在隔离项目中发送主会话用户原话「甲乙丙」，用 session/load 返回的消息 ID 和完整原话的 SHA-256 小写十六进制值替换示例。下列各行分别是 chain/source/mark、chain/source/list、chain/source/decide 的参数。关联目标取本项目活动 Spec 当前修订下的已有需求，来源 ID 和修订取自列表。

```jsonl
{"projectId":"P","key":"mark-1","request":{"sessionId":"S","messageId":1,"hash":"全文摘要","start":0,"end":6}}
{"projectId":"P"}
{"projectId":"P","key":"link-1","request":{"id":"来源ID","revision":1,"action":{"associate":{"requirementId":"R","specRevisionId":"V"}}}}
```

范围是 UTF-8 字节半开区间，示例选中「甲乙」，整条用 [0,9)。同一消息修订的相同范围复用身份，重叠不合并。两个写接口都返回 `id` 和 `revision`。项目内每次新操作使用新 key，同键同载荷重放原回执，来源不可读时重放也拒绝。写后重新 list 读取 projectId 与 items，避免把旧回执当作当前状态。

| 当前状态 | action | 结果 |
|---|---|---|
| pending | ignore / associate | ignored / proposed |
| ignored | restore | pending |
| proposed 或 stale | remove | pending |

来源不可核验时列表没有该行或占位，项目归档时拒绝请求。目标失效时仍可核验的来源显示 stale，两个目标字段均为 null。首版按本机单用户的项目、会话、角色、消息修订和全文摘要复核。未引入多用户权限系统、自动采集、搜索、详情或单独的计数接口。提议仅在来源列表显示。

## 证据与局限

- apiarist 隔离项目串行派发出处、关联两张脱敏校对卡，均 verified。调用方核对范围、规则、模型、声明及审计产物。纠正模型将重叠片段视为同一范围的判断，加入「甲乙」与「乙丙」反例。同模型校对不计独立反审。
- `cargo test -p apiarist-core --offline --lib chain::source` 实跑 8 通过、0 失败、0 忽略。[来源用例](../../crates/apiarist-core/src/chain/source/tests.rs)覆盖上表、会话迁移、摘要替换、原文改动、归档与同一 Store 双线程竞争。[迁移用例](../../crates/apiarist-core/src/chain/source/tests/upgrade.rs)用模拟 v39 验证备份可读、旧消息不回填，第二张表建表失败时第一张表回滚且版本仍为 39。
- `python scripts/knowledge_live.py` 单独运行 1 通过、0 失败、0 忽略。回环提供方按序收到 3 条用户原话，无重复。[联调断言](../../crates/apiarist-view/src/ui/tests_knowledge_reader/live/source.rs)通过生产 WebSocket 客户端确认知识授权不自动收录，停授权后可手动标记，重复请求回执相同，关联前后正式链路与当前发布响应逐值相等。提供方为测试替身，O21 直接调用 RPC，未覆盖原生来源界面。

## 批末验收与交接

基点 8a955e5，包含此前未提交的实现。`cargo test --workspace --offline --no-fail-fast` 实跑 16 组，1195 通过、0 失败、3 忽略（两个内网探测未跑，上述联调单独通过）。29 个 JSON 场景 789 步全部通过。全工作区 fmt、全目标 Clippy、行数、生产 panic、UI 资产、集成清单及文档检查通过。模式扫描 0 错误、87 提示。预热后运行 python scripts/perf_gate.py --gate，5 对构建墙钟均在预算内，噪声对 0。未测来源列表大规模读取延迟、CPU 或峰值内存。

后续进展见[原生需求来源验收](requirement-sources-native.md)。本批原计划在原生主会话选取片段，接项目来源列表和现有需求选择器。优先验证跨项目切换、延迟回包不能恢复已失权的引文、重复关联与过期目标解除。沿用现有视图测试基座和回环联调，复核正式需求链与发布指针不变。
