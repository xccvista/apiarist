# K03 问题与当前判定验收

2026-12-17 · V2-09 · FR-KN-16、17、18 · refactor/K03 · 8a955e5 加工作区 K01、K02。依据 [ADR 0025](../decisions/0025-knowledge-identity.md) 和[分册 18](../design/tech/18-knowledge-current-tree.md) §2、§5–6。仅核验发布前内核预览。

## 用例清单（先于自动化）

|编号|输入与动作|应观察结果|
|---|---|---|
|01|无快照建树、改名、移动、重启，同名异项目及越界、环|稳定 ID 与修订，单根单父，非法请求不落库|
|02|模型留目标与无卡观察，用户部分采纳，过期、重复、同键异载荷|目标单列，事实为空，不伪造卡。重试一次效果，过期保留候选|
|03|缺出处 W1、草稿、跨 Spec、无裁决、证据与句子不符|不得进入事实，原裁决不变|
|04|回放 1–9，冻结 E01、E03，质疑、提案、保存、再锁、W1 否定、未合入实验|格式保留，目标与已证实的单页能力分开|
|05|回放 10–12，同范围相反观察、配置更正、只换范围构建，再换编码器|争议时屏蔽双方，原裁决不改，范围与格式分别失效|
|06|追溯、必需、替代组、间接依赖、失效与父摘要|追溯不阻断，替代记录选中项，不完整组和失效链不进入父摘要|
|07|明确取代后撤回采纳或撤回 W1，重判与重复请求|不回退、不自动复活，保留旧依据|
|08|v33 升级、重启、失败写入|旧卡不自动加入，事务失败无半条回执|

## 内核契约与回退

- [知识门面](../../crates/apiarist-core/src/knowledge/tree/mod.rs)的 change 接受项目、Spec、操作键和 Request。baseline 为预览修订，actor 由可信调用方提供。Model 只能 Propose，User 可建树、修订、采纳、拒绝、撤回、登记争议或更正配置。Receipt 给出操作 ID 和修订，创建节点与提交候选时各自的操作 ID 即稳定对象 ID。相同键和请求返回原回执，异载荷拒绝。过期请求不写入，原有候选仍可比对，新请求正文由调用方保留。无新增 RPC、UI、网络权限或依赖。
- [Store v34](../../crates/apiarist-core/src/state/knowledge_tree.rs) 按 Spec 追加操作、操作者、采纳凭据和时间。首版用整份 Spec 的修订串行化写入。节点修订随改名、移动或环境切换递增。旧库升级不猜测问题归属，W1 更新触发代数递增，防止同毫秒撤回重判复活旧决定。失败回滚事务。需降级时停内核，另存现库及关联资产，验证升级前 v33 备份后配套恢复旧二进制，另行保留升级后新增记录。
- preview 在一次读事务中重放并核对证据。返回的是**受信维护端预览**，含未采纳原文。消费方只从 facts 和 goals 取有效句，保留限制、环境和 selected 依赖。summaries 是子树的有效句 ID 集，按 ID 去重。gaps 对应失效采纳，unmet_goals 表示缺少同取值同限制的有效证明。disputed 只供追溯。无有效事实的方面为未知。
- 观察以一张定稿卡的完整正文为一句。冻结出处沿用 K02。另复查 W1 证据的项目、状态和真实文件摘要。环境按问题分别更新。互斥方面、取值、限制和环境由人工核对，系统不推断自然语言矛盾。相反观测须用户显式 Challenge 才暂停事实，单纯提案无效。CorrectEnvironment 更正误标，不写 W1。替代组成员须同问题、方面、取值、限制和环境，按输入次序选第一项可用依据。引用只指向更早候选，间接依赖随上游重新计算。

## 实测与复验

本地模型经 apiarist 单独空项目、并发 1 执行两张校对卡。按 scope、任务描述、声明和实际产物审核，2/2 verified。采纳主父环失败不变、撤回采纳和 W1 分离的反例。模型把部分替代组问题理解为前序链，替代选择另由真实测试验证。同模型校对不计独立反审。

[回放](../../crates/apiarist-core/src/knowledge/tests/tree/replay.rs)从合成订单生成两份筛选结果和独立 UTF-8 CSV，每步只在断言端对照 [JSONL](../design/tech/fixtures/knowledge-current-tree.jsonl) 六个字段。1–2 范围未知，3–9 为单页 E03，10 争议且无当前范围依据，11 恢复 E03，12 范围未知。E01 全程有效，追加更换编码器后失效。第 2 步起跨页目标未满足，容量没有目标或实证。第 9 步用独立环境标记模拟分支，未执行 Git 合并。原生界面、实际发布、模型注入和 13–22 步未验收。

Windows x64，测试进程单独清除 APIARIST_CONFIG，设置新的临时 APIARIST_DATA_DIR。真实 Git 回归需要可写临时仓库。定向测试含[身份、升级及事务](../../crates/apiarist-core/src/knowledge/tests/tree/boundaries.rs)和[依赖与撤回](../../crates/apiarist-core/src/knowledge/tests/tree/dependencies.rs)。

~~~powershell
cargo test -p apiarist-core --lib knowledge --offline
cargo test --workspace --offline --no-fail-fast
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
bash scripts/check_rs_lines.sh
python scripts/unwrap_scan.py --gate
python .agents/skills/apiarist-rust-patterns/scripts/pattern_scan.py --gate
python scripts/perf_gate.py --gate
~~~

## 结果与下一阶段

- 8 项新增测试通过。知识定向 60 passed / 0 failed / 0 ignored。批末全量 1124 passed / 0 failed / 2 ignored，含视图 279 passed。原有内网窗口探测与模型裁决延迟冒烟仍忽略。v34 CLI SHA-256 为 5f3dc9db2b9697d81a4267cd3e450fcb2d486fa89e59ad63b30e71d887ac6982，以该构建执行 K00 回放和 K01 预演均通过。
- 工作区格式、Clippy 零警告、单文件行数、生产 panic、文档、集成清单通过。文档检查器 13 项通过。模式扫描 ERROR 0，保留仓内 WARN。性能门禁 5 对构建耗时均通过，未测大树重放、大文件摘要核对及持锁延迟。
- **建议进入 K04**，按 [ADR 0026](../decisions/0026-knowledge-publication.md) 在清单中固定决策修订、证据代数及实际依赖，切换前在同一事务复核。当前预览逐次重放事件并读取证据文件，文件系统与数据库不具备联合快照。先验证重试、中断和撤证后的屏蔽，再处理增量优化。
