# K05 原生回读与验收

2026-12-17 · refactor/K05 · V2-09 · FR-KN-01–06、16–19、21 · [K04](knowledge-k04-acceptance.md)。

## 实施前清单

|层次|操作|判据|
|---|---|---|
|结构|概览、Spec 和旧场景 13、26–28|当前区与快照维护分离，未发布不回退，旧内核仍能维护|
|交互|整理、单项采纳、预览、确认、重试|采纳不发布，完整计划过期拒绝，同键不重发版本|
|交互|逐句出处、历史、返回当前|按版本和有效摘要查原文，历史标明今日有效性，返回重新读|
|边界|无权、断线重连、切项目和迟到响应|清空过时内容，重查项目和版本，拒绝自报主体|
|回放|1–18 中的 13、15、17、18|范围为跨页、未知、跨页、未知，格式与已定目标不丢失，末步回看 13|

## 新增接口契约

客户端向内核发送请求。现有 WS initialize 验证令牌后进入本地单用户域，主体固定为本机所有者。该主体可访问活跃项目内全部节点、来源和资产，禁止修复。无多租户 ACL，令牌持有人与原生用户具有相同权限，不能证明物理点击。模型工具不注册这些方法。每次验证项目与 Spec，拒绝额外身份字段。只读不发变更事件，成功写入沿用 knowledge 域。失败通过 error.message 提示，旧端不支持时仍可维护。


三个方法均从 [dispatch_reader](../../crates/apiarist-core/src/endpoint/dispatch/knowledge_reader.rs) 进入 [reader::call](../../crates/apiarist-core/src/knowledge/reader.rs)。协议 v1，Windows 本地实测。参数为 projectId 字符串、specId 字符串和 request 对象。仅 current 允许省略 specId 或传 null，由内核按项目指针确定归属。响应含 projectId、归属已知时的 specId 和 page 对象。无需会话或文件写意图。未知请求、方法与动作不符、归属不符均拒绝。没有可配置的默认采纳或自动发布。

|方法|request.action 及其余必填字段|page 结果、失败与重试|
|---|---|---|
|knowledge/reader/get|current 无附加参数，history 带 version 字符串，excerpt 带 stamp 对象、sentence 字符串和 row 整数|只读。empty 表示未发布。current 给 catalog、stamp（version 和 effective_hash）及可空 previous。history 给当时 catalog、version、previous 和今日有效句 ID 数组 valid。excerpt 仅接受当前锚点，给 quote 与原定位。过期提示版本或依据已变化，缺件报错，不回退|
|knowledge/reader/get|review、prepare 均无附加参数|review 给 nodes、revision、items（id、input、action）。prepare 给完整 plan，含上版、修订、指纹及目录。两者每次分配新 key，未建树不能预览发布|
|knowledge/reader/change|change 带非空字符串 key、整数 baseline 和 [Change](../../crates/apiarist-core/src/knowledge/tree/mod.rs) 对象|changed 给操作 id 和 revision。原生使用 Create、Propose、Adopt、Reject、Withdraw。过期基线、冲突或无效依据拒绝，同键同请求返回原回执|
|knowledge/reader/publish|publish 带非空字符串 key、用户确认的完整 plan 对象|published 给版本 id 和布尔 changed。重验 K04 计划，异载荷或过期拒绝，同键同请求返回原结果。成功后重新查 current|

## 证据与复验

- 编排使用独立空项目，单并发。scope b05b5907-f29b-4e5f-9677-393a7c2452bb 的 e55344c3-4bd4-4d56-8cc8-e630493f13c1 和 526250c9-d904-4fd3-bdc1-03c3f2371561 均 verified。核查规则前缀、收尾声明和两份 audit.md。采纳切项目迟到、重连、采纳与发布分离和兼容反例。排除把交付验收轮次当知识版本的建议。同一模型校对，不算独立反审。
- [回放采集](../../crates/apiarist-core/src/knowledge/tests/tree/reader.rs) 比对实际 K04 目录与新接口返回值。[原生用例](../../crates/apiarist-view/src/ui/tests_knowledge_reader.rs) 在真实 ApiaristView 上通过 FakeKernel 回送同一批响应，检查事实、目标与格式选择器，点击历史、返回当前。额外文件 19.json 只记录第 18 步后回看第 13 步，未执行样例第 19 步。常规测试不设置环境开关时使用固定小样例。

|样例步|本次版本前缀|有效摘要前缀|范围实测|保留项|
|---|---|---|---|---|
|13|6ad002f5|c00aa9ea|跨页，限有权的匹配订单|E01 格式和跨页目标|
|15|6ad002f5|547d1de4|未知，撤证后无范围事实|同上|
|17|973eb48b|fc2be96f|跨页，限有权的匹配订单|同上|
|18|973eb48b|547d1de4|未知，资产失效|同上|

合成句使用 all 表示跨页。未知通过范围事实缺席与待验证缺口表达。回看 13 有原观察，返回 18 不再有该观察。重跑会分配新 ID，应对照同轮版本与摘要变化关系。

在仓库根目录的新 PowerShell 进程执行，采集成功再回送。

~~~powershell
Remove-Item Env:APIARIST_CONFIG -ErrorAction SilentlyContinue
$env:APIARIST_DATA_DIR = Join-Path $env:TEMP ('k05-test-' + [guid]::NewGuid())
$env:APIARIST_K05_CAPTURE = '1'
cargo test --offline -p apiarist-core --lib knowledge
if ($LASTEXITCODE) { throw '回放失败' }
Remove-Item Env:APIARIST_K05_CAPTURE
$env:APIARIST_K05_PLAYBACK = '1'
cargo test --offline -p apiarist-view -- tests_knowledge_reader scenario_runner
~~~

- Windows dev CLI SHA-256 为 caa38e157d853ac9c4e18148be173eff95aa809f314e38faf325047437a85c7a。独立数据根、真实 WS 另测 spec/create → 新建问题 → 提议目标 → 采纳 → 仍 empty → prepare → publish → 同键重试版本相同 → 按项目读取跨页目标 → history。两个隔离内核均已关闭。
- 定向内核 71/0/0，实际响应驱动的原生定向 6/0/0。首次场景 12 暴露行业链路无活动项目 ID 时被拦，已把该前置检查限定到知识页。批末 cargo test --workspace --offline --no-fail-fast 为 1141/0/2（通过/失败/忽略），视图 285/0/0。原有两项内网探测和模型裁决冒烟忽略。target/ui-scenario-report.json 全部 28 个场景通过，12、13、26、27、28 分别 38、14、14、7、13 步。Clippy 全目标零警告，行数、UI 资产、生产 panic 扫描通过。模式扫描 0 错误、87 条提示。预热后构建性能 5 对均在预算内，不能推断页面延迟。

## 后续

建议进入 K06。K05 只验证本机单用户、一个项目当前指针和单 Spec 目录。未实测真机窗口、读屏、旧版二进制互连或桌面至内核的整段自动化。断线后重读当前版，不重放写请求。切项目用例注入视图切换并扣住响应。维护区仍独立选择快照。历史展示当时出处及今日失效标记，逐字原文只允许当前有效句查询。没有新增依赖、数据库版本或自动迁移。停用新入口可继续走原维护方法。K06 需另外检查实际出站模型请求、显式绑定、接收端权限和预算，第一批人机一致性尚未验收。
