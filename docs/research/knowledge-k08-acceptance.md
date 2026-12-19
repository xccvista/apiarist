# K08 持续整备与验收

2026-12-17 · [分册 18](../design/tech/18-knowledge-current-tree.md) §3、§4.4、§6 · [O17](../decisions/0025-knowledge-identity.md)

## 开工契约和用例清单

K07 已有手写 Proposal、逐项决定、W1 复核、发布和接收端验证。缺少自动候选、片段身份和会话授权。K08 限单项目单 Spec。内核从明确选定的主会话用户原话、无路径的调研或代码摘录、执行卡生成提案。拒绝按路径扫描投影。会话默认关闭，仅处理授权后的新消息。目标和变更需明确标记，疑问、否定、进度和不明表达不能自动成为目标。每项绑定一个用户指定的节点，保留原文、位置、理由与同方面前序。无卡观察不能判真。

v38 在同一事务追加 K03 提案和来源索引。按项目、Spec、来源身份、修订及片段定位去重，手选和自动复用回执。跨节点重投报错。忽略可恢复，拒绝后重试不重开。仅本机用户逐项采纳或质疑，发布仍为单独动作。不写需求、任务、快照或裁决。

| 用例 | 操作与可判定结果 |
|---|---|
| A1–A2 | 同原话重复、手选和自动命中同一 ID。拒绝后重放不新增，忽略再恢复只动一项 |
| A3 | 截断与不明确输入只留草稿，采纳报错，当前版不变 |
| B1 | 旧基线、错误归属、跨项目、材料换版拒绝，另一节点保持原值 |
| B2 | 多项只采纳一项，未选仍待审，发布前当前版不变 |
| B3 | 调研和代码声称修复，无卡不能作为实测，执行观察须复核确证 |
| C | 旧库升级默认关闭，开启前与关闭后不采集，保留已存引用，排除助手消息和摘要 |
| D | 分别从空库回放手工与自动 1–22，核对原生页面、新会话、续聊与 worker 收包 |

## 入口与复验

Windows，refactor/K08，基点 8a955e5，含前序未提交成果。通过 apiarist 在无工作目录的隔离项目串行派发来源、边界、补充三卡。逐项核对 scope、模型、派卡规则全文、声明和 audit.md。三卡均 verified，仅提供 A1–B3 负例设计。同模型补充不计独立反审。舍弃模型假设的批量接口、额外日志和任务状态要求，按 K03 单项决定实测。

沿用本机用户 knowledge/reader/change，外层 projectId、specId、request。下列字段均在 request 内。先通过 knowledge/reader/get 的 review 取得 revision 和节点 ID。

- watch 传 baseline、session、target。target 含 node、aspect、limits，传 null 关闭。一次只授权一个主会话对应的节点，修改节点后须重新授权。开启只处理新落库的用户 text，故障只记录日志。关闭保留旧候选。识别只将单行“目标：”或“变更：”后的明确内容作为待审目标，其他表达保守留草稿。规则匹配有局限，不能保证识别自由文本含义。
- intake 传 baseline、selection。selection 含 target、source、hash、truncated。hash 为完整原文 UTF-8 的 SHA-256 小写十六进制。source.type 为 message 时给 session 和消息 id，research 或 code 给无路径知识材料 id 和从 1 起的 line，execution 给 card 与 environment。截断由调用方标明。相同定位重试返回首次 id 和 revision，须重读最新基线。换版或删除后原引用仍保留，决定前复查失败需重新选取。不同会话分别核对。
- review 返回 items 中的 origin，记录 quote、source、hash、reason、previous 和 node_revision。使用 change 动作传 key、baseline 与 change 对象，Ignore、Restore 分别接候选 ID，已忽略项见 ignored。Adopt、Reject、Challenge 和发布沿用原入口。执行环境由选取方指定，决定时核对节点和 W1。新库和 v37 升级默认无授权。迁移失败按既有备份恢复，保留旧库与材料后重试。

在空白合成库按以下命令复验。两个捕获变量同时开启仅保存自动路径。先运行内核，再以同批数据驱动 GPUI。普通全量回归不设捕获变量。

~~~powershell
$env:APIARIST_K08_AUTO='1'
$env:APIARIST_K05_CAPTURE='1'
cargo test -p apiarist-core --lib knowledge --offline
$env:APIARIST_K05_PLAYBACK='1'
cargo test -p apiarist-view --offline -- tests_knowledge_reader
~~~

手工和自动各从独立空库跑完 1–22。自动回放把夹具输入转为用户消息、代码摘录和执行卡，11 项均有来源，调研材料另测。第 10 步初跑发现异值观察可直接取代原结论。已限制自动建议取代为同值同限制的执行补证或明确的目标变更，原冲突断言通过。第 16 步仍拒绝旧基线。第 19 步回看 E13 后返回，第 20 步无 B_ONLY_74。第 21 步仅容量目标，第 22 步重开 Store 验证 E22。

独立核对 target/k05-replay 与 k06-replay 同步号 JSON 的版本、有效摘要、逐句引用、正文及限制，预算均 32768。k07-replay 的继承与仅目标分别等于末轮完整请求和其中的范围目标。下表为一次运行前缀，复跑按当轮比对。

| 步 | 版本 | 有效摘要 | 句数 | 范围观察 |
|---|---|---|---|---|
| 13 | 8a3c5aac | d8ae6367056e | 3 | 跨页 |
| 15 | 8a3c5aac | 52a893022b29 | 2 | 未知 |
| 17 | aaa7a54b | 16adb7d62da7 | 3 | 跨页 |
| 18、20 | aaa7a54b | 52a893022b29 | 2 | 未知 |
| 21 | 1e180dfb | 364adb406daf | 3 | 未知 |
| 22 | b3d65596 | 3a6690a683b4 | 4 | 跨页 |

另用临时空配置启动新构建的 CLI serve。建 Spec 和根节点，通过 knowledge/source/create 保存两行材料，intake 选取第二行。关闭并重启进程，重投原请求后仍为修订 2、同一候选 ID、原句 CLAIM，current 为空。关闭隔离内核。

## 结果和边界

内核定向 90 通过，原生视图定向 7 通过，均无失败或忽略。cargo test --workspace --offline --no-fail-fast 共 16 组，1161 通过、0 失败、2 忽略（内网窗口探测和模型裁决），其中视图 286 通过。工作区全目标 Clippy、行数、生产 panic、UI 盘点通过。模式扫描 0 错误、87 提示。构建墙钟门禁首次与视图回归重叠，2/5 对超预算，未达 4/5 阻断线。空闲复测 5 对均在预算内、0 噪声。无新依赖。

本卡验证规则提取与原生回读。未新增授权界面，未用语义模型自主扫描仓库或自动识别材料截断。无路径材料由用户提供，不能识别复制粘贴的投影。未验收自由文本识别质量、相似候选提示、未指定节点收件箱、正式需求关联、并发确认 UI 或真实模型回答质量。建议下一步先补原生授权和未归类候选验证。K09 需另行确认 O20，建议单一主归属、跨 Spec 只读引用并复核权限、拆并保留旧 ID 追溯、导出遇手改停止覆盖并保留恢复副本。
