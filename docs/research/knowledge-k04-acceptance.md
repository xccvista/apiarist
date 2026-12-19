# K04 本地发布与恢复验收

2026-12-17 · refactor/K04 · 8a955e5 加工作区 K01–K03 · V2-09 · FR-KN-02、17、19、21。依据 [ADR 0026](../decisions/0026-knowledge-publication.md)、[K01 §2–3](../design/tech/19-knowledge-k01.md)、[K03 预览](knowledge-k03-acceptance.md)。

## 实施前清单

|编号|操作|预期|
|---|---|---|
|01|v34 升级、未发布、待审、用户确认|不自动发布，清单无未采纳正文，受管文件可核验|
|02|按分册 18 续跑 13–18，重复采纳与发布、撤证、迟到、补证、资产失效|范围依次为跨页、跨页、未知、未知、跨页、未知，目标和格式保留|
|03|空指针与已有版各注入写前、写后提交前、提交后响应前中断并重开|旧、旧、新，重试只有一次成功事件和引用，隔离残留|
|04|相同输入不同键、同键异载荷、同基线并发、后继发布后旧操作重试|无空版本，拒绝冲突，只有一方成功，回执不倒退指针|
|05|手改、缺件、撤证后重建、清单损坏、磁盘写入失败|隔离差异，重建字节一致，失效不复活，损坏清单不回退|
|06|项目错配、权限收紧、重判、历史返回、过期读取|拒绝越权与混版，历史保留当时判断并区分今日有效性|
|07|派生期间证据或权限变化、事务失败|不提交半版，W1 保留，不泄漏引用或成功审计|

## K04 内核调用契约

[发布门面](../../crates/apiarist-core/src/knowledge/publication/mod.rs)供可信内核调用。本阶段只增加 Rust 类型和 Store，不更改 RPC、客户端 JSON、原生界面、会话或依赖。每次调用指定 Store、项目和 Spec，Authority 由可信适配层提供稳定主体、操作者与授权判断，不允许从客户端自报。首版只支持本地用户和单 Spec，同一项目不能用另一 Spec 的计划改写当前指针。授权回调不能重入 Store。

|输入与方向|输出、失败与幂等|
|---|---|
|[prepare](../../crates/apiarist-core/src/knowledge/publication/publish.rs) 需要 Read 与 Publish|Plan 包含项目、Spec、可空前版、输入修订、指纹、节点、允许的目标与观察、缺口。预览与 current 可供对照。节点、来源、资产权限缺失拒绝整次请求。此处没有接收端裁剪|
|publish 接受非空操作 ID 和用户确认的完整 Plan|先鉴权，按项目及发布操作键核对主体与请求摘要。相同请求返回原 Published，含版本 ID 与 changed，异载荷拒绝。无差异只写回执。基线或证据变化拒绝切换，计划留在调用方供重比，未提交的操作没有成功版本号|
|[current](../../crates/apiarist-core/src/knowledge/publication/read.rs) 接受可空 Stamp|未发布为 None。否则同次返回目录、节点详情、句子与依据索引，Stamp 固定版本与有效内容摘要。版本或有效性变化须整体重读。只从发布集合中收窄，替代项也须在同版内有效。无观察时不得推断已验证|
|excerpt 接受 Stamp、句子 ID、出处行 ID|同一读事务回查逐字片段，拒绝失效句、异句锚点或旧 Stamp，不接收文件路径|
|history 指定版本，额外要求 History|返回前一版本、当时目录和今日仍有效的句子 ID。只供追溯，不切指针，不恢复证据权限|
|[repair](../../crates/apiarist-core/src/knowledge/publication/files.rs) 指定版本并要求 Repair 与 Read|先验证已提交清单及授权，完整则返回 false。受损时从清单复原到新目录，文件摘要逐项相等才保留原目录差异并替换派生件。清单损坏停止读取，不回退。isolate_orphans 在写锁下隔离无清单的正式目录，返回数量|

## 一致性、维护与回退

[Store v35](../../crates/apiarist-core/src/state/knowledge_publication.rs) 新增发布、项目指针、操作回执及逐版资产关联。树修订、采纳 ID、证据代数和哈希、快照与锚点、实际依赖、环境、限制和规则随清单冻结。资产账本按真实 Spec 去重，逐版关联单独保留，引用中的已删除资产不能进入自动清理。资产失效或变更时推进关联裁决代数，恢复文件或重判不能直接恢复原采纳。

派生位置为数据根下 knowledge-releases / 项目 ID 的 SHA-256 / 发布 UUID。包含 index.md、按节点 ID 命名的 Markdown 和 evidence.json。正文不含生成时间。文件逐个写入、设只读并同步。临时目录以 pending- 开头，永不用于读取。重新获取 SQLite 写事务，复查权限、回执、基线和证据，目录改名并再验，清单、引用、成功审计、指针和回执原子提交。未提交的正式目录由维护入口隔离至 quarantine-。pending- 可能仍有写者，不自动删除。手改及孤立内容留在私有目录供人工核对，不能作为检索输入。

SQLite 事务不能冻结外部文件系统。在线每次复检受管文件和证据，异常时拒绝或收窄。Windows 已验进程退出重启，未模拟整机断电或底层存储失写。目录同步在 Unix 执行，Windows 检查目录仍在位。未测大清单持锁时间、项目删除后的残件治理与全平台权限。降级时停内核，保留 v35 库、资产和派生目录，另行验证升级前备份，用匹配旧版程序在隔离位置恢复，核对新增操作后再切换。

## 复验与结果

本地模型通过 apiarist 独立空项目串行执行中断及回执、撤证及损坏两张校对卡。逐卡核查 scope、派卡规则、任务、声明与产物，2/2 verified。采纳旧回执不换指针、同卡重判按事件区分和手改保全的建议。未提交版本号不对外承诺。同模型校对不计独立反审。真实地址、配置和运行数据未入库。

- [顺序回放](../../crates/apiarist-core/src/knowledge/tests/tree/replay.rs)从同一项目继续到[发布与读取](../../crates/apiarist-core/src/knowledge/tests/tree/publication.rs)。只在断言端读取 JSONL 预期。13、14 跨页 E13，15、16 未知，17 跨页 E17，18 未知。目标保留，E01 有效，容量未证实。核验逐字出处、旧请求拒绝、恢复资产和撤裁重判不复活、历史不切指针。以两个 Store 在暂存点交错写入验证同基线竞争，另查权限和证据在派生期间变化。
- [恢复测试](../../crates/apiarist-core/src/knowledge/tests/tree/recovery.rs)在无前版和已有前版下各启动 4 个子进程，分别在写前、暂存后、指针等写入未提交、提交未回包时以退出码 77 直接退出。重开真实库，前 3 个断点保持原指针，最后一个可见新版。复核重试、引用、审计、孤立目录和回执。通过 SQLite 页数上限触发真实 SQLITE_FULL，未占满主机磁盘。另验受管路径被占用、回执写入中断、缺件和手改重建、清单损坏、v34 升级未发布。

Windows x64 MSVC。测试进程移除 APIARIST_CONFIG 并指定独立临时 APIARIST_DATA_DIR。全量测试需可写临时 Git 仓库和启动子进程。

~~~powershell
cargo test -p apiarist-core --lib knowledge --offline
cargo test --workspace --offline --no-fail-fast
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
bash scripts/check_rs_lines.sh
python scripts/unwrap_scan.py --gate
python .agents/skills/apiarist-rust-patterns/scripts/pattern_scan.py --gate
cargo build --workspace --offline
python scripts/perf_gate.py --gate
python docs/research/k00_replay.py ./target/debug/apiarist.exe
python docs/research/k01_dry_run.py ./target/debug/apiarist.exe
~~~

## 验收结论与下一步

- 知识定向 69 passed / 0 failed / 0 ignored。批末工作区 1133 passed / 0 failed / 2 ignored，含视图 279 passed。忽略原有内网窗口探测和模型裁决延迟冒烟。CLI v35 SHA-256 为 eda65e532f11823f5524cee10522864d389ba653d14d5853f357e279518037b8，K00 和 K01 均复验通过。
- fmt、Clippy、文件行数、生产 panic、文档与集成清单通过，文档检查器 13 项通过，模式扫描 ERROR 0，已有 WARN 保留。构建性能首轮明细 1/5 超预算，未达 4/5 阻断阈值，脚本汇总误写全部在预算内。回归结束后单独复测 0/5 超预算、0 对噪声。两次退出码均为 0，不能推断发布延迟。
- K04 内核通过。建议进入 K05，先落实原生客户端与内核间的鉴权和版本回读，覆盖未发布、缺件、无权和历史返回。Authority 当前由测试替身提供，未接实际 UI 或模型端点。恢复为显式维护调用，未接启动自动修复。K05、K06 需分别验证人和模型实际读到的内容，尚未完成产品级第一批验收。
