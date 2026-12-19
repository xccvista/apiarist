# K07 续聊与编排读取

2026-12-17 · refactor/K07 · 基点 8a955e5 和 K06 工作区 · V2-09 · FR-KN-18、20、21 · [O19](../decisions/0027-knowledge-visibility.md)

## 开工前用例清单

|对象|操作|可观察结果|
|---|---|---|
|主会话|已撤证观察被旧助手、工具块和旧摘要复述，压缩后继续或解除|实际请求无旧片段，保留本地用户原文，不单发工具返回|
|编排|用户显式指定接收端、范围与任务子集，旧上游与账本有越界内容|仅发送交集及任务本身，错误端点、旧尝试与撤权后禁止重发|
|回放|空库 1–22，回看 E13，切同名 B 再回 A，十万行目标，E22 重启|无 B_ONLY_74，格式与限制保留，目标不是实测，主会话和 worker 实收一致|
|迁移|既有库、旧会话和未授权 scope|不自动授予权限，旧协议仍能运行|

## 基线与实现

K06 仅在发送前加入本次投影。旧助手复述、工具返回和摘要仍可能通过历史进入新请求，压缩还会把历史发给摘要模型。worker 原先只读任务、上游和账本，核对器另发产物。三张脱敏校对卡通过 apiarist 串行派发，均已核对规则、任务归属、声明与文件。第二张偏向凭据，追加纠偏卡才明确旧报告 OLD_PAGE 和账本 OLD_FORMAT 两个探针。同模型纠偏不算独立反审。

- [历史与请求预算](../../crates/apiarist-core/src/knowledge/delivery/history.rs) 共用历史选择。曾绑定过的主会话最多续用上一个用户轮。绑定或解除时记录边界，受管压缩只在本地推进边界并清除工具窗口，原话保留，不再提交全文做模型摘要。已解除的会话在新边界之后仍按短窗口续聊。未绑定过的会话沿用原行为。
- 每次外发重查当前版、接收端、修订、有效摘要及句 ID。若旧轮引用无法完整保留，剔除旧轮重算。当前轮若已有工具调用且先前依据不再匹配，停止发送并提示另起一轮。新发布要求显式重新授权。授权不能撤回已经交给传输层的请求。
- [worker 适配](../../crates/apiarist-core/src/worker/loop_chat/mod.rs) 复用 run_turn。任务自身要求保留，受管编排不自动加入缺少逐句出处的上游声明和工作态账本。必要临时约束须写在任务正文。受管任务无独立执行会话时停止。正常核对每次外发复查执行代次、目标端点和当前依据。窗口核对不转发受管编排的事件正文。任务产物不直接采纳或发布。
- v37 增加 kn_history_floor、kn_scope_grants、kn_worker_grants。复用 K06 的绑定和发送尝试记录。旧库不补授权。回退时先解除知识绑定，保留旧会话供核对。需要降级程序时恢复升级前备份，避免手改 schema_version。

## 编排授权协议

WS v1 客户端向内核发起，沿用本地握手令牌与活跃项目校验，无文件写意图。未注册为模型工具。入口为 [dispatch_reader](../../crates/apiarist-core/src/endpoint/dispatch/knowledge_reader.rs)，实现为 [scope::call、inherit 与 Review](../../crates/apiarist-core/src/knowledge/delivery/scope.rs)。未增加原生编排授权控件。建议先新建空编排并暂停，创建任务取得稳定 ID，授权后再恢复。对已在运行的任务不能追补已经发出的内容。

|方法|输入|返回与重复调用|
|---|---|---|
|knowledge/scope/get|必填字符串 projectId、scopeId、endpointId、model|只读。revision 整数从 0 开始，receiver 是接收端指纹，bound 为布尔值。接收端匹配时返回原 grant 和 taskSentences，其他情况下 grant 为 null。读取不授予权限|
|knowledge/scope/set|上述四项及 baseline 整数、receiver 字符串、grant 对象或 null。可选 taskSentences 为任务 ID 到句 ID 数组的映射，默认空对象|返回新 revision。只接受当前基线，重复旧写入拒绝，应重读再决定。授权覆盖整个编排，未列任务含后续新任务默认继承；列出的任务只保留指定子集，空数组不注入。解除传 null 和空映射|

父级 grant 同 [K06](knowledge-k06-acceptance.md)，需要独立确认，主会话授权不会转移。项目、编排、来源、任务归属、版本或接收端不匹配时返回 error.message「编排知识授权不可用，请核对项目、版本、接收端和任务后重读」。任务收窄不改变父级版本、主归属和历史。执行时复核活跃项目、任务代次、运行状态、租约、授权修订、接收端及证据。解除后不重用受管账本。

## 回放与复验

Windows，按 [K06 复验命令](knowledge-k06-acceptance.md) 依次设置 APIARIST_K05_CAPTURE 和 APIARIST_K05_PLAYBACK。先运行 cargo test -p apiarist-core --lib knowledge --offline，再运行 cargo test -p apiarist-view --offline -- tests_knowledge_reader。内核 83/0/0，原生 7/0/0（通过/失败/忽略）。[起点](../../crates/apiarist-core/src/knowledge/tests/tree/replay.rs) 从空库执行 1–12，再经过 13–18 的显式发布与失效、19 的历史页，最后由 [后续步骤](../../crates/apiarist-core/src/knowledge/tests/tree/resume.rs) 切项目、采纳容量目标、核验 E22 并关闭重开 Store。目标与预期只在断言侧比较。原生视图通过 FakeKernel 回放同批页面，HTTP 由回环 SSE 测试提供方接收。

|步骤|版本前缀|有效摘要前缀|范围观察|实收句数|
|---|---|---|---|---|
|13|d5c6ce22|21897f3039cf|跨页|3|
|15|d5c6ce22|e9286683cb9b|未知|2|
|17|ea00fa7a|9d59bd9ef4f8|跨页|3|
|18、20|ea00fa7a|e9286683cb9b|未知|2|
|21|dbd379ca|c54206b27b0c|未知|3|
|22|ba0cfbbf|dc98ccfa832a|跨页|4|

19 回看 E13，标明已失效，返回当前仍未知。20 另建有同名节点的 B，确认 B_ONLY_74 在 B 可见且不在 A 目录和实际请求中；迟到回包另有原生测试。21 起十万行仅为目标。22 保留 E01、跨页目标、E22 观察和「仅有权的匹配订单」。target/k05-replay 与 target/k06-replay 逐项核对完整版本、有效摘要、句键、正文和限制。target/k07-replay 中继承任务四句与主会话相同，仅目标任务只获范围目标。重跑会生成新 ID。

[worker 实收测试](../../crates/apiarist-core/src/knowledge/tests/tree/delivery/worker.rs) 使用真实 LlmWorker 与合成提供方，另测错误端点、错误代次、无执行会话、旧基线、越界授权、正常核对和撤权后核对停发。[多轮测试](../../crates/apiarist-core/src/knowledge/tests/tree/delivery/history.rs) 检查压缩、旧摘要与工具块、有效轮复用、撤证重算和 v36 升级。

## 进程与门禁

另用临时 APIARIST_DATA_DIR 和合成配置启动新版 apiarist serve。回环测试提供方响应流式请求，返回固定声明和核对 verdict。复验顺序如下。

1. 通过 CLI rpc 创建 Spec，用 reader 的 review、change 依次建立问题、提议 DEMO_GOAL、采纳。限制为 PERMITTED_ONLY。prepare 后显式发布，保存 current 的 stamp。
2. kernel/shutdown，等待进程退出，使用同一临时目录再次启动内核。current 的完整 stamp 与重启前相同。
3. orchestration/scope/create 建空编排，pause 后 task/create 创建 llm 任务。用 knowledge/scope/get 获取接收端指纹与基线，set 授权目标并按任务 ID 收窄，回读 bound 为真，再恢复编排。
4. 依任务 ID 回读到 verified。测试提供方共收到两次 POST，只有执行请求含合成目标和限制，max_tokens 为 32768。核对请求只使用该任务提交的合成产物。完成后关闭隔离内核。此项单独检查实际调度与进程重启，22 步回放中的 E22 用例执行的是 Store 重开。

批末 cargo test --workspace --offline --no-fail-fast 的 16 组共 1154 通过、0 失败、2 忽略（真机窗口和内网模型裁决），含视图 286 通过。cargo fmt、全工作区全目标 Clippy、单文件行数、生产 panic、UI 盘点、集成清单、文档检查、13 项文档自测与差异检查通过。模式扫描 0 错误、87 条提示。性能门禁预热后五对均通过，噪声对 0，仅测 Windows 当前工作区构建墙钟。没有引入新依赖。

## 验收边界

本轮验证读取和传输，未评估真实模型回答质量、长期对话效果或大规模容量。第 1–12 步核查内核预览，未逐步发送模型请求。补充的关联工作、需求链路和并发交付界面未在本卡验收。下一步 K08 按空项目重放自动提案，保持用户采纳、证据裁决和发布分离。
