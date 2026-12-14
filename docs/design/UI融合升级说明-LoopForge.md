# apiarist UI 融合升级：LoopForge 经验的概念落地

> **历史资料 · 非现行需求或待执行任务**。旧编号、完成状态、数值仅对原文有效；已固化约束按现行指南与 ADR 复核。 见[文档地图](../README.md)。

> 日期：2026-11-21 · 对象：`docs/design/apiarist-ui-prototype.html`
> 备份：`docs/design/_backup/apiarist-ui-prototype.before-loopforge-20261121.html`
> 依据：《LoopForge 调研与融合方案》 + `product.md` / `architecture.md` / ADR 0004·0006·0007·0008

---

## 1. 这次改的是什么（一句话）

原型的 8 个视图（会话 / 编排 / 收件箱 / 资产 / 归档 / 能力 / 模型 / 审计）功能齐全，但**彼此孤立**——用户要自己记住"这个改动来自哪个会话、哪次授权、有没有测试证据、最后归到哪份资产"。

本次新增第 9 个视图 **「交付链路」**，把散落的事实按**一个需求**串成一条可回溯的链；同时把 LoopForge 最有价值的三个机制（需求贯穿、客观证据、主副驾接管）翻译成 apiarist 单用户本机场景下的形态。

---

## 2. 三条核心融合（做了什么 / 为什么）

### 2.1 需求贯穿双模式 → 「交付链路」视图

- **LoopForge 原设计**：对话与 SOP 两种工作方式挂在同一「需求」上，每个节点声明产物与依赖，全程可追溯。
- **apiarist 痛点**：`Spec` 已经是需求载体（有 requirements / tasks / design），但它是静态清单，没有把"这次需求实际发生了什么"串起来；会话、审计、资产各看各的。
- **落地**：新增 `view-lineage`，以 Spec 为锚点（`LINEAGE_LINKS` 演示映射真实实现应由内核外键给出），把链路渲染成 8 个阶段：

```
01 意图 INTENT → 02 计划 PLAN → 03 执行 EXECUTE → 04 客观证据 EVIDENCE
→ 05 授权 GOVERN → 06 改动 CHANGE → 07 资产 ASSET → 08 追溯 TRACE
```

  每个节点是一张可点击卡片，跳回原始视图并定位到对应会话 / inspector 标签。状态用绿（已完成）/ 黄（待确认或待补证据）/ 焦糖（进行中）区分。顶部切换"需求主线"下拉即可换一个 Spec 看它的完整链路。

### 2.2 客观证据门禁 → EVIDENCE 阶段 + 证据徽章

- **LoopForge 原设计**："脚本退出码是证据，Agent 说'我测过了'不是证据"——这是整个可靠性哲学的基石。
- **落地**：链路第 04 阶段专门收集 `run_script` 的真实结果（`EXIT 0` / 测试统计），用绿色「证据通过」徽章；没有测试证据的节点标黄「待补证据」，并写明"完成状态需由退出码背书，不采信 Agent 自述"。编排运行中的合并核对节点标注为独立 verdict（编写者不审查自己产物）。

### 2.3 三挡授权模式 → composer 授权段控（confirm / memory / auto）

- **LoopForge 原设计**：每次确认 / 智能代批 / 完全自动，高风险或未授权自动转人工。
- **apiarist 适配差异（关键）**：LoopForge 的"智能代批"依赖一个**无工具、无凭证的独立审查模型**来判断多人共享会话里"当前发言人是否被授权"，防止他人发言注入。apiarist 是**单用户本机**，没有"他人发言越权"这个威胁面，所以判定放在本机内核即可。
- **落地**：三档翻译为 apiarist 语义——
  - `每次确认`：所有写操作与越界访问逐次弹确认（最保守）
  - `记忆代批`：已有路径前缀 / 工具类别记忆本会话自动放行，未命中再问（ADR 0006 现状）
  - `授权内自动`：授权范围内顺序执行
  - **三档共同底线**：跨会话目录写入硬拒绝先于授权、破坏性操作一律进决策收件箱（ LoopForge "高风险转人工" 的同构机制）。
- 段控位于聊天输入框顶栏，点击「说明」弹出三档对比；链路视图 GOVERN 阶段也显示当前档位及其来源（本机判定）。

### 2.4 主副驾接管 → 链路视图运行态接管条

- 当关联 Spec 的编排处于 working 时，链路视图顶部出现接管条：暂停 / 恢复 / 直接接管，对应 LoopForge 的 `pause / resume / take over`，强调"不靠在会话里插话改现场"。

---

## 3. 刻意没有吸收的部分（边界纪律）

| LoopForge 能力 | 是否吸收 | 原因 |
| --- | --- | --- |
| 团队共享会话 / 多人 Main Bot / 发言人绑定 | ❌ | apiarist 定义为单用户本机工作台（product.md §1、U8） |
| 独立审查模型代批 | ⚠️ 概念吸收、实现不照搬 | apiarist 无多人越权威胁面，判定归本机内核；不使用远端独立模型 |
| 工程级 SOP 流水线 / 阶段门 / 角色矩阵 / 评审轮次 | ❌ | apiarist 非目标明确排除（product.md §5） |
| Sub-SOP / 打回 / 任意节点重跑 | ❌ | 同上；编排 cockpit 已有自己的两时钟 + 怀疑梯机制，不叠加 |
| 工程级 RSI 自动改写 SOP / 角色 | ❌ | 涉及流程资产自动改写，超出 apiarist 当前范围 |
| Docker socket 沙箱 / 多租户 | ❌ | apiarist 是 Windows 本机、OS 级沙箱另行裁定（U9、UNKNOWN） |
| 10 种编码 CLI 执行器 | ❌ | apiarist 只调远端模型，本机不部署（U4） |

> 一句话：**吸收"可追溯 + 证据 + 分级放行 + 受控接管"的理念，拒绝"团队流程治理 + 自动改写 + 多租户"的形态**。这与 lok 产品定位一致，也和之前融合方案的 P0/P1 建议对齐。

---

## 4. 改动清单（文件级）

`docs/design/apiarist-ui-prototype.html` 增量修改，未触碰既有逻辑：

- CSS：新增链路视图 / 证据徽章 / 授权段控 / 接管条样式（`<style>` 末尾）
- HTML：新增 `view-lineage` section；composer 顶栏插入 `#authSeg`
- JS：
  - 新状态 `S.authMode`、`S.lineageSpec`
  - 新函数 `renderAuthSeg / setAuthMode / showAuthExplain / lnCard / lnStage / renderLineage / lnTakeover / ssFindOrch` 等
  - `VIEWS` 加入 `lineage` 导航项
  - `renderAll` / `switchView` 接入 `renderLineage`
  - 事件委托新增 `auth-mode / auth-explain / ln-spec / ln-jump / ln-takeover`；`change` 监听新增 `lnSpecSel`

验证：JS 语法 `node --check` 通过；9 个视图 section 与新函数 / DOM id / 事件 case 全部核对齐全。

---

## 5. 下一步建议

1. **评审确认**：先确认三挡授权的语义与 apiarist ADR 0006 的分级记忆是否完全一致（当前 `memory` 档直接复用了既有记忆行为）。
2. **真实数据接线**：`LINEAGE_LINKS` 目前是演示映射，落到 GPUI 实现时应由内核按"需求外键 / 仓库范围"返回关联会话，视图不自建映射。
3. **概念验证**：在原型里走一遍"链路 → 点证据节点跳回会话 → 核对 EXIT 0 → 看改动 → 追溯审计"，确认这条主线真的降低了理解成本。
4. **再融合**：若后续要做 RSI，建议从"链路健康度评分（只读诊断）"起步，而非直接自动改写流程。
