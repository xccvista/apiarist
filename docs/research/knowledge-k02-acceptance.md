# K02 出处与旧数据验收

2026-12-17 · V2-09 · FR-KN-02、04–06 · [ADR 0025](../decisions/0025-knowledge-identity.md) · [K01 §4](../design/tech/19-knowledge-k01.md) · [W1](../decisions/0021-knowledge-verdict-w1.md)

## 实施前清单

基线 8a955e56f09c17011202b9f4a413b6806da06df4。旧构建 K00 OK。建卡只存原始 JSON，裁决读取传空锚点。A 表示 ADR 0025 工程约束，M 表示其迁移与失败，K 表示 K01 兼容矩阵。

|编号|功能点|基准|前置状态|步骤|期望|层级|
|---|---|---|---|---|---|---|
|01|结构化出处|A|冻结中文|重复引用同位置|仅一条逐字核验记录|Store|
|02|区间|A|多字节原文|首尾、截断、负偏移、越界、错字|只接受完整匹配字节|Store|
|03|归属|A|不同 Spec 同名来源|混用引用|不建卡|Store|
|04|事务|M|正常引用|注入出处插入失败|新卡和出处全部回滚|Store|
|05|活源|A|已确证|编辑工作副本|原裁决读为失效|门面|
|06|冻结输入|A|同源冻结卡|编辑工作副本|冻结裁决不受影响|门面|
|07|撤销|W1|冻结卡|撤销快照|快照依据失效|门面|
|08|资产|A|保留文本|改写或回收|资产依据失效|门面|
|09|旧卡|K|无引用或仅展示字段|升级并重开|不伪造出处，原语义不变|迁移|
|10|历史映射|M|可核验与损坏引用|升级两次|分类唯一且不重复|迁移|
|11|中断|M|旧库|注入迁移失败|保持旧版本，备份可读|迁移|
|12|隔离|A|另一项目|混用证据或指定错误项目|拒绝越界|RPC / Store|
|13|撤证|W1|活跃证据|证据失效|先判证据链失效|门面|
|14|旧接口|K|K00 两项目|重放并比较|定稿、未决、缺证拒绝保持原义|RPC|

## 接口与判定

既有 knowledge/card/create 接收可选 provenance，仍按原样返回。未传、null、只有 source 和 seq 的展示对象或空引用列表均无结构化依据。建议使用下列对象，anchors 为数组。也接受直接引用数组或单个带 kind 的引用对象。引用内字段必填，支持 ref_id、doc_hash、quote_offset、quote_text 的同义拼写，不允许未知字段。顶层展示字段不参与核验。

~~~json
{"source":"D","seq":1,"anchors":[{"kind":"source","refId":"<源 ID>","docHash":"<冻结正文 SHA-256>","quoteOffset":0,"quoteText":"中"}]}
~~~

- 客户端经原握手请求内核，沿用快照归属。显式 projectId 必须匹配。源和冻结引用以本卡快照 ID 加源 ID 定位，验证项目和 Spec。docHash 是完整原始正文 SHA-256 小写十六进制，quoteOffset 是非负字节起点，终点为起点加非空引文 UTF-8 字节数。区间左闭右开，大小写、空白和换行均不归一。相同引用仅核验落一行，重复建卡仍创建新卡。
- source 同时核对冻结文本与工作副本。升级时允许按原冻结文本建立历史引用，之后按活源重新判定。snapshot_doc 仅依赖冻结文本，重新派生保留旧材料，显式撤销才触发 snapshot_revoked。材料存在不代表对新构建适用。
- asset 的 refId 为同项目已保留或归档的资产 ID。只从登记的规范路径读取，受项目根目录约束，按现有内联文本上限 2 MiB 校验 UTF-8 与实际摘要。文件不可读或变化时不能沿用旧结论。此限制只用于结构化文本引用，W1 裁决证据仍按资产账本判定。web、message 不作为本卡可逐字核验的新引用。
- 新结构化引用格式或核验失败时通过原错误帧拒绝整张卡，不追加成功审计。旧展示对象照常保留。knowledge/verdict/decide 校验显式项目及证据、取代对象的项目归属。knowledge/verdict/list 原有 status 保留写入态，effectiveStatus 为 Stale 时按现有 reason 反馈。撤回和取代继续遵循 W1 优先级。此处只计算单卡引用，替代组、问题采纳与父摘要交给 K03。

## 升级与回退

v33 使用原有升级前备份与迁移事务。kn_origin_checks 以 card_id 为键，outcome 记录捕获当时的结论，anchor_count 记录唯一引用数。verified 表示引用逐字核验成功，gap 表示无结构化引用，invalid 表示旧结构不能核验。后两者都不能据此自动采纳。缺口保留 W1 行为，损坏引用保守失效。逐次读取重新验证现场，不能把迁移时的 verified 当作今天有效。当前没有新增面向用户的出处查询方法。

发生升级错误先停止写入，保留原库、备份与失败原因，在隔离目录校验旧备份完整性、版本、行数和既有深链。修复故障后在副本重跑升级，核对新旧差异再切换。回退旧内核须配对恢复升级前副本，先核对升级后新增数据，不能直接让旧内核打开 v33 库。

## 复验

在仓库根运行。将环境变量 K02_OLD_CLI 指向 K00 记录的原始 v32 可执行文件。脚本只使用临时库和占位配置，真实配置与运行数据不入库。

~~~powershell
cargo build --workspace --locked --offline
cargo test -p apiarist-core --lib knowledge --offline
python docs/research/k00_replay.py ./target/debug/apiarist.exe
python docs/research/k01_dry_run.py ./target/debug/apiarist.exe
python docs/research/k02_replay.py $env:K02_OLD_CLI ./target/debug/apiarist.exe
~~~

[跨版本复验脚本](k02_replay.py)用 v32 创建三张有裁决的卡，经 v33 升级，拒绝错误项目及截断引用，新建一张有否定裁决的活源卡。保存工作副本并重启后，旧活源确证与新活源否定同时失效，冻结及展示卡的 W1 确证保持。旧快照链接未变，独立 v32 备份完整性检查通过。K00、K01 复验亦通过。Windows x64 MSVC，未访问真实业务库。

本地模型通过 apiarist 独立空项目并发 1 执行两张文档校对卡，按 scope、任务、声明和实际交付复核，2/2 verified。采纳 UTF-8 边界与事务回滚反例，排除超出 K02 的树节点推断。模型未写仓库，校对不计独立反审。

## 运行结果

- v32 构建 SHA-256 见 [K00](knowledge-k00-baseline.md)，v33 为 726b82d0e3a5f32db0eb24d6d504417d374876de92961819486a40e299208f9e。复验关闭内核后只读盘点合成项目，1 份快照、4 张卡、4 条活裁决、4 条处理记录、3 条逐字出处、1 项缺口、0 项异常。重启出现内置编排技能已存在的告警，不影响本次断言。
- 01–08、12–13 的[门面与 Store 测试](../../crates/apiarist-core/src/knowledge/tests/provenance.rs)及 09–11 的[升级测试](../../crates/apiarist-core/src/state/test_migrations/knowledge_origins.rs)共新增 11 项。知识定向 52 passed / 0 failed / 0 ignored。12、14 另经 RPC 验证。资产原文改写和裁决证据回收分别验证，未逐一实测所有文件系统异常。
- 全量首次运行遇显式配置与默认路径重复，隔离后遇沙箱禁止临时 Git 初始化。最终在允许临时 Git 操作的环境中，仅对测试进程移除 APIARIST_CONFIG，设置全新 APIARIST_DATA_DIR，执行 cargo test --workspace --offline --no-fail-fast，1116 passed / 0 failed / 2 ignored，含视图 279 passed。忽略项为原有内网窗口探测及模型裁决延迟冒烟。原环境配置去重问题未改动。
- 工作区 fmt、Clippy 零警告、单文件行数、生产 panic 扫描、模式扫描、UI 资产和文档检查通过。模式扫描仍有仓内提示，ERROR 为零。性能脚本默认五对构建用时通过，不能据此推断大库迁移或资产复查延迟。文档检查器 13 项通过。
- 仅验证 Windows 隔离样例。未实现原生逐句追溯、问题与依赖组判定、发布和模型读取。完整 22 步仍按后续卡验收。
