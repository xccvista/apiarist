# K06 新会话读取与验收

2026-12-17 · refactor/K06 · V2-09 · FR-KN-17、20 · [ADR 0027](../decisions/0027-knowledge-visibility.md) · [原生回读](knowledge-k05-acceptance.md)。

## 实施前用例清单

|层次|操作|判据|
|---|---|---|
|迁移|v35 既有会话升级|默认无授权，无自动注入|
|授权|主问题、只读参考、换题、撤回、项目错配、旧基线、端点变化|按用户明确授权的接收端和版本绑定，切题保留前次引用|
|投影|未授权来源、缺失依赖、候选、预算缺一字节|过滤整句与依赖，不能泄露名称、数量或路径，基础请求超限停发|
|传输|429 或 5xx 后撤权、撤证或端点变化|每次尝试重新组装，不能重发旧正文|
|回放|同轮 1–18 中 13、15、17、18，从新会话实际接收请求并对照原生页|范围依次跨页、未知、跨页、未知，保留目标、限制与 E01 格式，输出预算 32768|

## 接口与授权边界

客户端通过 WS v1 initialize 进入 K05 本机单用户域。仅令牌持有人操作，不注册为模型工具。不能据此证明真人点击或多租户隔离。入口见 [dispatch_reader](../../crates/apiarist-core/src/endpoint/dispatch/knowledge_reader.rs) 和 [授权复检](../../crates/apiarist-core/src/knowledge/delivery/mod.rs)。活跃主会话与活跃项目必须匹配。不需要文件写意图。

|方法|输入|返回与失败|
|---|---|---|
|knowledge/binding/get|sessionId、projectId 字符串|revision 整数，session 会话名，endpoint 端点名、model、receiver 接收端指纹可空。bound 表示存在未解除的决定。grant 为接收端匹配时的原授权，非实时可发送集合。首读 revision 为 0，无记录不注入|
|knowledge/binding/set|同上，加 baseline 整数、receiver 字符串、grant 对象或 null|返回新 revision。解除时 grant 必须显式为 null，接收端已删除时可传空字符串。基线冲突、跨项目、越界或版本变化均拒绝。错误见 error.message，重读后重新确认，禁止盲重试|

授权对象包含 specId、primary 字符串，stamp 沿用当前页的 version 与 effective_hash。references 为可选只读节点 ID 数组，默认空。sentences 为授权句 ID 数组，sources 为相应证据资产 ID 与来源 reference 数组。budgetBytes 为非负整数。原生页用 8192 字节，展开主问题后可增加只读参考，确认时整体替换。仅查看不会授权。接口可进一步收窄句和来源。新发布必须重绑，旧绑定可解除。无可用授权时不回退到历史版。

- v36 增加 [绑定及尝试表](../../crates/apiarist-core/src/state/knowledge_binding.rs)。按会话追加修订，尝试保存用户消息 ID、绑定修订、版本、有效摘要、实际入选句 ID。随会话删除。记录点为发送前，不能证明接收成功。既有会话无自动授权。停用时解除绑定，退回旧程序前按迁移前备份恢复，避免直接降库版本。
- [发送投影](../../crates/apiarist-core/src/knowledge/delivery/project.rs) 先核对端点、项目、版本和证据，再取节点、句、来源交集。优先主问题，显式必要依赖连同限制整组处理。目标与观察分列，只附节点标题、环境、限制和最小引用。无观察按未知处理，不列隐藏项或数量。未建模为必要依赖的父级语义不能自动推断。
- 复用 run_turn，派生数据仅插入当次出站请求。按最终 JSON UTF-8 字节保守估算输入，预留至少 32768 输出。基础请求放不下时停止，包括探测失败且兜底窗口过小。仅绑定请求关闭底层自动重试和重定向，每次应用层重试从未注入的请求重算。绑定、端点或版本改变停发，同版撤证可继续发送其余可用句。已交给传输层的内容不能追回。

## 同轮复验

Windows，基点 8a955e5 加既有未提交成果。使用隔离临时数据根与合成材料。先由 apiarist 编排两张脱敏规则校对卡，均 verified，采纳端点变化、退避时撤权、缺来源和预算边界反例。同模型校对不算独立反审。模型校对与下列 HTTP 测试分开。

~~~powershell
Remove-Item Env:APIARIST_CONFIG -ErrorAction SilentlyContinue
$env:APIARIST_DATA_DIR=Join-Path $env:TEMP ('k06-'+[guid]::NewGuid())
$env:APIARIST_K05_CAPTURE='1'
cargo test -p apiarist-core --lib knowledge --offline
Remove-Item Env:APIARIST_K05_CAPTURE
$env:APIARIST_K05_PLAYBACK='1'
cargo test -p apiarist-view --offline -- tests_knowledge_reader
Remove-Item Env:APIARIST_K05_PLAYBACK
~~~

[内核样例](../../crates/apiarist-core/src/knowledge/tests/tree/delivery/mod.rs) 在同一轮 1–18 的四个检查点各开新主会话，通过真实 run_turn 向回环 HTTP 测试提供方发送，提供方记录 JSON 并模拟 SSE。对照 target/k05-replay 与 target/k06-replay 同名 JSON 的 stamp、句键、正文及限制。[原生视图](../../crates/apiarist-view/src/ui/tests_knowledge_reader.rs) 使用 FakeKernel 回送同批页面，点击历史再返回当前。19.json 仅表示回看第 13 步。版本及摘要前缀随重放重新生成。

|步骤|版本前缀|有效摘要前缀|页面与实收范围|句数|
|---|---|---|---|---|
|13|6c99de45|3f657cdd4e5d|跨页|3|
|15|6c99de45|cd962205a361|未知|2|
|17|a9b77317|57a63bc027f5|跨页|3|
|18|a9b77317|cd962205a361|未知|2|

四次均保留跨页目标 all、E01 格式 UTF-8 CSV 和限制「仅有权的匹配订单」。未知时没有范围观察。逐句键、正文、限制、完整版本和有效摘要一致。内核定向 80/0/0，视图 7/0/0（通过/失败/忽略）。[边界测试](../../crates/apiarist-core/src/knowledge/tests/tree/delivery/boundaries.rs) 覆盖差一字节、缺必要依赖、换题、解除及 503 后撤权、撤证和更换端点。真实视图点击授权与内核出站分层验证，未连真实模型评估回答质量。

## 批末检查

- 隔离临时数据根启动新版 apiarist serve，使用合成接收端。CLI 经 WS 执行 session/new、knowledge/binding/get、knowledge/binding/set（null）、再次 get，确认无绑定且修订 0 → 1，随后关闭隔离内核。非空授权由原生交互与内核 HTTP 用例分别验证。
- cargo test --workspace --offline --no-fail-fast 共 16 组，1151 通过、0 失败、2 忽略（内网窗口探测与真实模型裁决）。其中视图 286 通过。fmt、全工作区全目标 Clippy 零警告、行数、生产 panic、UI 盘点、清单一致性、文档检查与 13 项文档自测通过。模式扫描 0 错误，另有 87 条提示。overflow 原内联测试与 HEAD 去除外层缩进后逐行一致。
- 预热后 python scripts/perf_gate.py --gate 五对均通过，噪声对 0。Windows 仅采集构建墙钟，基准与候选均用当前工作区。不能推断请求时延或内存表现。未引入新依赖。

## 后续

第一批四个检查点通过。K07 从空项目重放 1–22。重点检验旧回复复述、摘要、工具块、历史返回、重启和编排范围收窄。当前仅保护新注入片段，未解决续聊中模型回复复述旧事实。worker 不继承授权。容量、跨项目完整回放、会话标记提议和关联工作汇总均未验收。
