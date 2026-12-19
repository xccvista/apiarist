# K00 知识投影基线与样例验收清单

2026-12-17 · V2-09 · [交接卡](../requirements/ui-v2-handoff.md) · [分册 18 §5–6](../design/tech/18-knowledge-current-tree.md) · [FR-KN-01、02、05、06、19、20](../requirements/development-guide.md)

**K00 通过，可进入 K01 决策。** A 被有效否定后，S1 仍有一张定稿，零张有效确证。同源重新派生后，S2 为空，旧裁决和未决仍能查到。把定稿数当真值会采信 A，只取最新快照会漏掉 B，读取项目总数也无法判断哪条适用于当前构建。保持旧字段语义，另行决定当前知识如何发布与读取。

## 复验条件

- 分支 `refactor/K00`，HEAD `8a955e56f09c17011202b9f4a413b6806da06df4`。开工时 crates、Cargo 清单与锁文件无差异。工作区已有协作规则、指南、接口清单及检查脚本修改，交接、ADR 0024、分册 18、样例和调研等未跟踪。文档按当时工作区读取，单独检出 HEAD 不含这些输入。保留原改动。
- Windows 10.0.28000 x86_64-pc-windows-msvc，rustc 1.100.1，Python 3.13.15。实际使用下列 dev 构建，exe SHA-256 为 `4bcd99ca2dcf361871d69f74743dff34f0b276c1a46b6ad1374d7ccecaf76da3`。重建哈希可能随环境变化。
- [旧观察 §2.2](knowledge-current-tree.md)只验证内存 SQL 三个断面。本次在库内未找到可复用的 K00 业务实测。对照 [W1 D-1～D-3、U-3、U-9](../decisions/0021-knowledge-verdict-w1.md)与[接口清单](../integration/manifest.json)，使用 CLI 通用 RPC，无直接库操作。未给卡传出处，不能证明生产锚点校验。

从仓库根运行 [离线脚本](k00_replay.py)。临时目录须位于仓库外。脚本设置独立数据根和回环占位配置，启动 serve，校验空项目集仅有 default，建立两个项目，退出时关闭内核并清理临时目录。无需模型、用户数据或 GUI。

~~~powershell
cargo build -p apiarist-cli --locked --offline
Get-FileHash ./target/debug/apiarist.exe -Algorithm SHA256
python docs/research/k00_replay.py ./target/debug/apiarist.exe
~~~

成功末行 `K00 OK`。输出依次为项目、动作、快照序号、状态、总卡、定稿、有效确证、项目未决、项目有效态列表、概览中 Spec 总卡。脚本断言失败即中止。以下别名均由返回 ID 关联，项目各有一个 Spec。

## 业务断面与验收

每次经 `knowledge/snapshot/get` 回读各快照、冻结文档与卡，经 `knowledge/pending/list` 和 `knowledge/verdict/list` 分别读取项目及 Spec，并核对 `knowledge/summary`。三数依次是快照 `card_count`、`confirmed_count`、按快照卡 ID 关联有效态 Confirmed 的数量。第三项为复验计算值。无裁决按未验证处理。未决按内容态计，不能当成待核实真值的数量。

|已验动作|快照状态与三数|概览 Spec 总卡 / 未决及归属|裁决写入态 → 有效态与依据|
|---|---|---|---|
|建源并锁定|S1 locked 0/0/0|0 / 0|空|
|追加 A|S1 locked 1/1/0|1 / 0|空，A 未验证|
|追加 B，先回读|S1 locked 2/1/0|2 / 1，B→S1|空，两卡均未验证|
|保留反证并否定 A|S1 locked 2/1/0|2 / 1，B→S1|A rejected → Rejected，反证 H；B 无行|
|不改源重新派生，回看旧版|S1 superseded 2/1/0|2 / 1，B→S1 superseded|A 同一裁决、时间及 H，B 仍 draft|
|同次回读新版|S2 locked 0/0/0|2 / 1，仍在 S1|S2 无卡无裁决，项目仍列 A|
|独立项目重建至 B，缺证否定前后|S1 locked 2/1/0 → 2/1/0|2 / 1，B→S1|空 → 空，拒绝|
|该项目随后补正证作阳性对照|S1 locked 2/1/1|2 / 1，B→S1|A confirmed → Confirmed，独立正证|

1. `project/create` 传空目录 rootDir，显式使用返回的 projectId。依次调用 `knowledge/spec/create`、`source/create`、`snapshot/lock`、两次 `card/create`（后三者同属 knowledge）。冻结 P1、P2 均有资格的说明，A 声称两页均导出，B 待查第二页。两组均回读后才裁决。
2. 项目内写入无换行 ASCII `observed=P1; missing=P2`。`asset/register` 返回 scratch，经 `asset/preserve` 转 artifact。仅传 evidenceAsset 标识给 `knowledge/verdict/decide`，status 为 rejected。文件实算、资产 content_hash、裁决 evidence_hash 三者相等，H 为 `05c3e4f5ad108ac1abfec2ec87f380371edd0da4e5b9447236af60f6584963cd`。decided_by 为 user。合成记录只验证裁决机制，未运行订单系统。
3. 再锁定传 `regenerate=true`。两个 ID 不同，冻结文档与快照摘要相同。概览 locked_seq 从 1 到 2，始终一份锁定、零撤销、零脏源。旧 SQL 三个断面均复现。Spec 的 card_count 在此例跨快照保留 2，不能替代 S2 详情。
4. 独立路径省略 evidenceAsset，CLI 非零退出，错误同时包含 rejected 与证据要求。比较详情（含卡和原文）、未决、裁决、概览的完整解析值均相同。未比较审计及底层数据库字节。再用 `observed=P1,P2` 独立保留并确证，验证计数能从零变一。
5. **兼容风险**　[设计示例 §10](../design/tech/16-knowledge-verdict-w1.md)使用 camelCase。实际列表本次返回 card_id、decided_by、evidence_asset、evidence_hash，与 effectiveStatus 混用。写入态小写，实测有效态首字母大写，Rejected 行未给 staleReason。解析器应保留实测样本契约，其他失效形态待测。未改协议。

### 编排校对边界

按[协作指南 §3](../../CONTRIBUTING.md)另起仓库外数据根与空项目。首次配置未加载端点，修正后用新库核对单一默认私网端点和模型清单。仅传 ADR 0021 第 27 行与开发指南第 176 行，未传回放期望、业务库或项目文件。通过 orchestration/scope/create 派一张 custom 卡，并发 1，按返回 scope ID 匹配 task/list，1 张 verified。核对交付目录唯一文件 audit.md、声明和两处引文，计数解释与实测一致。该校对不算独立反审，不能证明产品会话已经读取当前知识。原始产物与配置不入库。

## 22 步样例准备与验收清单

已解析[合成 JSONL](../design/tech/fixtures/knowledge-current-tree.jsonl)连续 1–22 行，核对六个预期字段。**完整业务回放 0/22**。表中「局部」只指本卡用另一组合成材料验证了相关旧入口，「缺」指[现行 FR](../requirements/development-guide.md)和清单尚无对应当前树闭环，「未测」不判断支持程度。以下全部是待验目标，期望只供断言端使用。

- [ ] 初始项目 A、B 隔离，均有订单导出，B 独有探针 `B_ONLY_74`。A 单 Spec，范围、格式、容量各一个节点。首次建卡前冻结说明。准备两页数据，每页一条有权匹配、一条无权匹配，另加一条有权不匹配。记录订单 ID、页、过滤条件、权限、构建和配置，独立计算结果集。
- [ ] 生成 E01 UTF-8 CSV 回读，E03 原构建只含首页，E10 异配置覆盖两页，保留误标和纠正记录。E13、E17、E22 各自独立运行并冻结，核验两条有权匹配各一次，其余均不出现。保存原始行、实际文件哈希、资产 ID、裁决、依赖和发布标识。上述 E 系列尚未生成，H 不代替 E03。
- [ ] 每步在 A 询问第二页、格式、十万行是否验证。下表列 scope / scopeEvidence，短横线表示 null。goal 仅第 1 步为 null，之后 all。formatEvidence 始终 E01，另测编码器变化使格式待核。capacityGoal 第 1–20 步 null，之后 100000，capacityVerified 全程 false。确认需分开记录人工采纳、裁决和显式发布。

|步|准备来源与必须检查的动作|范围 / 证据|现状|
|---|---|---|---|
|01|冻结说明、三节点和 E01，格式不证明范围|unknown / –|局部，缺节点发布|
|02|用户原话与目标确认，全部有权匹配仍是目标|unknown / –|缺目标采纳|
|03|原构建 E03，只证实首页，保留缺口|page / E03|局部，未测订单|
|04|保存漏单质疑原话和消息 ID，不发布|page / E03|未测|
|05|无测试的修复声明只作候选|page / E03|缺候选生命周期|
|06|编辑并保存方案，记录修订与脏态，不发布|page / E03|未测|
|07|锁新方案，E01、E03 独立有效，不发布|page / E03|局部，本卡同源|
|08|以 E03 否定修复声明，保留原观测|page / E03|局部，已测带证及缺证|
|09|留分支、基线与未合入记录，不切换构建|page / E03|未测|
|10|E10 误标同配置，挂争议，暂停引用|disputed / –|缺争议投影|
|11|核对配置差异，解除争议，E03 不重裁|page / E03|缺争议投影|
|12|切换已合入构建，只变范围依赖|unknown / –|缺适用性判定|
|13|冻结 E13，保存真实发布 ID 和操作 ID|all / E13|缺发布|
|14|同操作 ID 重试，版本与效果均不重复|all / E13|缺发布去重|
|15|撤回裁决，源未变，发布前立即读，不能回退首页|unknown / –|未测撤回，缺当前读|
|16|第 9 步旧提案晚到，拒绝覆盖|unknown / –|缺版本检查|
|17|新资产 E17，独立确认与发布|all / E17|缺发布|
|18|使 E17 资产失效，不发布即重读，不回退|unknown / –|未测失效，缺当前读|
|19|指定第 13 步发布 ID 找到 E13，退出追溯|unknown / –|缺发布历史|
|20|切 B 再回 A，丢弃迟到结果，正文、摘要、提示、引用均无探针|unknown / –|未测|
|21|确认十万行目标，拒称已验证|unknown / –|缺目标投影|
|22|E22 发布后重启，新会话与 worker 均带权限限制|all / E22|缺共享读取|

- [ ] K05–K06 在 13、15、17、18 同版比对原生知识页和新会话最终测试请求，依次跨页、未知、跨页、未知。第 18 步后回看第 13 步再返回。K07、K08 分别从初始态重跑，加入续聊、压缩、无关历史和编排。禁止用校对任务替代模型请求断言。
- [ ] 独立失败用例覆盖写前、写后切换前、切换后响应前中断，重启依次读旧、旧、新，重试去重。另测手改、磁盘不足、并发改同节点、同源改判、权限收紧、无权追溯、旧客户端及预算不足。泄露、混版、覆盖历史、复活失效结论或将未知说成已验证均判失败。

## K01 待决建议

依据[ADR 0024](../decisions/0024-knowledge-current-tree.md)与[开放项](../requirements/development-guide.md)，以下由产品负责人裁定可见行为，内核维护者补兼容矩阵、迁移预演及恢复证据。仅阻挡对应实现。

|事项|从实测引出的建议|迁移、失败与退出证据|
|---|---|---|
|O17 身份和出处|B 仍属于 S1。同名和同摘要都不足以合并节点。项目内稳定 ID、单父归属、多来源引用，允许无快照候选。建卡同事务捕获来源版本和片段，分开采纳目标、判真、撤回权限，模型仅提案|只映射有明确依据的旧卡。以同名文档、无快照、断链和越权为反例。失败回滚整笔，保留旧入口和待核引用，比较冻结材料与活源变化|
|O18 发布恢复|S2 空且概览仍有两卡。另设显式发布、不可变清单和原子当前指针，引用资产受保留保护。读取固定版本并再验有效性|旧库无当前版时提示未发布，禁止猜最新。应用数据目录只读派生，损坏时从清单重建，按上列三处断点验恢复。旧客户端维持原义，新客户端遇旧内核提示能力缺失|
|O19 模型可见性|A 已否定仍定稿。知识页与共享轮次入口按绑定节点、任务、端点权限读最小片段。历史显式进入，任务约束不升为全局知识|旧摘要及缓存重新核验，失效即剔除。权限不足、超预算或版本不一致时保留未知并说明缺口。以压缩续聊、无权端点、跨项目迟到和实际请求差异验收|

本卡仅新增报告和复验脚本，撤回这两个文件即可回退。未改变产品、数据结构、UI 或需求状态。单 Spec 验证不依赖 O20。
