# ADR 0021 · 知识真值裁决 W1：三处设计修正生效与四项遗留裁定

日期：2026-12-09 · 状态：`USER` 裁定（用户 2026-12-09 批准按调研建议执行：D-1/D-2/D-3 接受，U-3/U-5/U-9 按建议方向裁定，U-8 登记后关闭）
影响：解冻 [17 号文](../design/tech/17-knowledge-verdict-w1-impl-plan.md) T1–T6 六张实现卡；[16 号文](../design/tech/16-knowledge-verdict-w1.md) §15 待裁定表全部关闭或定向
关联：[ADR 0020](0020-agent-execution-api.md)（worker 与主会话同一执行面）、[知识投影·资产账本调研](../research/knowledge-projection-and-assets.md) §9.4 W1

## 1. 背景

16 号文是 W1（知识真值裁决数据地基）的详细设计，落代码前有三处对上游草案的修正（D-1/D-2/D-3）与九项待裁定（U-1…U-9）悬而未决。2026-12-09 对全部未决项做了外部调研（时态表模型、构建系统 freshness 判定、审计 actor 惯例、SLSA 凭证生成边界、数据血缘捕获时机），本 ADR 收拢裁定结果。U-4/U-6/U-7 已由 17 号文 §0.1 预检以代码锚点关闭，结论同步登记进 [evidence.md](../research/evidence.md) §12（U-8）。

## 2. 裁定

### D-1 一卡一条活裁决：`card_id` 主键，历史走只追加的 `audit_events` —— 接受

行业同构：SQL Server 系统版本化时态表（SQL:2011）即「current 表只存当前数据，历史进独立表且禁写」。草案的自增主键 + 普通索引允许一卡多条同时存活，「当前态是哪条」靠 `MAX(rowid)` 猜——正是研究 §3.1 批评的「不靠时间戳猜」。对价：历史只在审计（`detail` 必须含 `from` + `to` 才可回放，16 号文 §9.1 已写死）。

### D-2 `stale` 不落库，读侧现算 —— 接受（含连带影响）

行业同构：cargo fingerprint 的脏态、内容寻址构建系统的新鲜度，都是「记录的 hash vs 现场状态」现算，从不存过期标志列——存下来的派生标志必须有追全所有源变更的写路径背书，否则必然脱钩。**连带影响（已确认接受）**：stale 的呈现与收件箱通知推到 W2；W1 只保证读得到正确有效态。

### D-3 `decidedBy` 不入参，内核固定写 `'user'` —— 接受

行业惯例：审计 actor 由服务端从已验证上下文取得，绝不取未验证的客户端输入（OWASP ASV 8.6；审计中间件明文 "never directly from unverified client headers"）。若 `decidedBy` 是入参，模型自称 `user` 即可自升 `confirmed`，16 号文 §5.3「模型不得自升」纪律归零。单用户本地场景下 `'user'` 语义 = 来自人通道（视图/CLI）的调用；将来多用户须从认证上下文派生，而非放开入参。

### U-3 跨轴约束：W1 不加，W2 渲染层过滤 —— 裁定

`kn_cards.status`（内容态）与 `kn_verdicts.status`（真值态）正交。强绑「finalized 才能 confirmed/rejected」会造出「未定稿就不能否定」的死结，而「已否定的错误路径」恰要求把错在哪写清楚。**渲染时过滤比写入时约束合适**：裁决表保持事实记录，W2 投影正文只收录 `finalized` 且已裁决的卡。W2 设计时落实，此处立照。

### U-5 `kernel` 自升接线：维持延后，接线须单独 ADR —— 裁定

行业同构：SLSA 的核心边界是「凭证必须由构建平台在用户不可控的步骤里生成」——生成边界即信任边界。映射：内核自升只走内核内部确定性路径（不经 RPC、不给工具面入口）才可信。W1 只交判定函数不接线；未来 ADR 必须回答「哪类 run 算确定性证据 + 生成边界在内核内」。

### U-9 `kn_provenance` 生产写路径：方向定「创建时捕获」，W2 波接线 —— 裁定

三个候选中：渲染时回填 = 事后补录血缘（行业共识：昂贵且漂移）；新增 RPC = 多一个可伪造入口，违反 RPC/工具面最小化。**取「改造 `knowledge/card/create`：落库时把 `provenance_json` 规范化成行」**——出处与卡同事务、天然一致、无新入口。W1 边界不动（表 + Store + 读消费先行，`anchors` 恒空休眠）；详细设计留 W2 与渲染同波。

### U-1 立本 ADR 并登记台账 —— 本文件即是

W1 T1–T6 登记进[重构任务台账](../design/refactor-tasks-for-local-model.md)，经 apiarist 编排派发给本地模型执行。

### U-8 `FACT/S` 登记进 evidence.md —— 已办

17 号文 §0.1 对 U-4/U-6/U-7 的三条预检结论（带代码锚点、可回读）已按 A 级登记进 [evidence.md](../research/evidence.md) §12。

## 3. 外部依据（2026-12-09 调研）

- SQL Server 系统版本化时态表（current/history 表分离，历史表禁写）：learn.microsoft.com · SQL:2011 时态模型（MySQL 提案同构）
- cargo `compiler::fingerprint`（脏态由 hash 比对现算）；OxyMake（内容寻址工作流，rustc 内部文档 / arxiv 2606.20989）
- OWASP ASV 8.6（审计日志须记录事件者身份）；Auditstream（actor 取自已验证会话，绝不取客户端头）
- SLSA Provenance v1.0（凭证由平台生成，生成边界 = L1/L2 分界）：slsa.dev
- 数据血缘「写入时捕获 vs 事后补录」：Precision Federal（retrofitting is expensive）；OpenLineage dbt 教训（标识事后修正需 replay）；Datameer（事件即发射 vs 周期扫描）