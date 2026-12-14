# 同类软件的做法：审批倒计时 / 设置页 / 数值控件 / 主题

> 检索日期：2026-12-05。用途：给 `docs/design/session-tab-gap-checklist.md` 的 #50①、#85、#92
> 与「跨会话待批收件箱」新条目找外部参照，避免闭门定口径。
>
> **证据分级**（沿用 `docs/research/evidence.md` 的口径）：
> - `FACT/A` — 一手：官方文档、官方 schema、项目源码原文。
> - `FACT/B` — 二手：第三方介绍、包页面自述，未回到一手核对。
>
> **不采信边界**：本文只回答「别人怎么做、为什么这么做」，**不构成本仓的行为规格**。
> 不据本文改 RPC 方法名 / JSON 字段 / 既有 UI 行为，也不据本文引入新依赖。
> 外部数值（超时秒数、档位范围）只作合理性参照，本仓真值仍以代码常量为准。

## 1. 审批倒计时与超时语义

### 1.1 Termdeck —— 卡片底部倒计时 5 分钟，问题卡/计划卡不倒计时

`FACT/A` <https://termdeck.io/docs/permissions>

- 授权卡**底部**显示倒计时，上限 **5 分钟**；无人应答即判 `denied`，**代理继续往下走**（不卡死轮次）。
- **问题卡与计划卡不倒计时**——只有「要不要放行这次操作」这类审批卡才倒计时。理由是这两类卡
  等的是用户的**内容输入**，超时判否没有意义。
- 卡顶用彩色风险词标注等级：`Low` / `Medium` / `High` / `Critical`。
- 被拒的卡在会话流里**留一行 `denied` 标记**，不是抹掉卡片。
- 待批项有**三个入口**：会话流卡片、approval inbox（收件箱）、外部推送。

与本仓的对应：#50① 的 300s 倒计时 + 会话流卡落 `timeout` 档已同形；
「问题卡/计划卡不倒计时」与本仓 `ui/approval_countdown.rs::has_live_countdown` 只认审批卡一致。
**三入口中的 inbox 本仓没有**，见 §4。

### 1.2 iapeer —— 超时必须**分层排序**，让最外层的 fail-closed 先赢

`FACT/A` <https://raw.githubusercontent.com/agfpd/iapeer/HEAD/docs/17-approval.md>

- 一条审批链路上有多个独立超时（broker default-deny **300s** < 客户端 fetch **600s** < hook **900s**），
  文档明确要求**排序**："让 broker 的 default-deny 总是先赢"。
- 语义是 **fail closed**：谁先到期都不放行。

要点不是具体秒数，而是**顺序约束**：真正判否的那一层必须**最早**到期。若客户端等审批的通道
自己先超时，它会先看到「对端无响应」，于是把一个仍在等待的请求渲染成假终态。
本仓已核实当前无冲突（见 §5），但这条约束要写成红线，防止以后加更短的连接/请求超时踩上去。

### 1.3 guardian-hook —— 过期判 denied，但**代理可以再问一次**

`FACT/B` npm 包页（`guardian-hook`），未回到源码核对

- ASK 开 **5 分钟**；过期即 `denied`，且**代理可以再发起一次**同样的询问。
- 这个窗口刻意压在 Claude Code 的 **600s** hook 超时之内——与 §1.2 是同一条排序约束的反向用法。

## 2. 设置页：Claude Code 的 `/config`

`FACT/A` <https://code.claude.com/docs/en/settings>

- **一个** Config 页签，**只列一小组个人向选项**，不是全量 key 的清单。
- 选中即改、**自动保存**，没有「保存 / 取消」按钮。
- 支持命令行式写法 `/config key=value` 直达。

对照本仓：治理设置在「设置」里已有独立分区，字段来自内核 `settings/get` 的 `schema`。
可借鉴的是「少而当场生效」，**不借鉴**的是「只暴露一小组」——本仓治理字段是审计口径的一部分，
不宜为了观感再砍。

## 3. 数值控件的可用性口径

| 结论 | 出处 | 级别 |
|---|---|---|
| number input 不适合大幅变动数值；**范围大或需要精确值时必须允许键入** | Carbon Design System（number input / slider）、Setproduct 数值输入指引 | `FACT/B` |
| slider **禁用极大范围**（例如 1–1000），且 slider **必须配一个 number input 显示当前值** | Carbon Design System slider 指南 | `FACT/B` |
| stepper variant = **居中的可输入框 + 两端 −/+**；方向键按 step 倍数跳 | Pega 数值控件指引 | `FACT/B` |

三家口径收敛到同一句：**大范围 + 精确值 → 键入优先，滑杆顶多当辅助**。
本仓治理设置里的数值项（归档窗口、预算阈值一类）据此定为：
**可键入 + 档位预设**（#85 子项），**不引 Slider 组件、零新增依赖**；
枚举语义的项（如归档窗口档位）改**单选**，不做成连续数值。

## 4. 主题：Zed 的声明式主题

`FACT/A` <https://zed.dev/docs/themes> 、<https://zed.dev/docs/extensions/themes>

- 主题就是 `themes/*.json`，配**版本化 JSON schema**（当时 v0.2.0）。
- 结构：`name` + `appearance: light|dark` + 一组**语义 `style` 键**
  （`background`、`foreground`、`editor.background`、`element.background`、`border`、`syntax.*`）。
- 换主题**零代码**——因为代码里引用的一直是语义键，不是具体颜色。

本仓 `docs/plugin-and-capability-boundary.md:83` 已把「视图主题」定成对标 Zed 声明式方向。
由此得出 #92 的落地顺序（原「本期不做」改判为「依赖 token 层，分两步」）：
**第一步** 建语义颜色 token 表，把散落的 `rgb(常量)` 收进去；**第二步** 才谈切换。
token 层落地前，「切换主题/配色方案」不进命令面板——只换一半会比不换更糟。

## 5. 本仓现状核对（2026-12-05）

- **超时排序红线（§1.2）**：grep 全 `crates/`，除 `APPROVAL_TIMEOUT_SECS = 300` 外，
  等审批链路上没有更短的自身超时——只有 `tool_profile.rs` 的 HTTP 2s、
  `industry/validate.rs` 的 toolgen `timeoutMs`（1000..=120000，默认 30000）、
  `store.rs` 的 SQLite `busy_timeout` 5s，均不在「等用户裁定」的窗口上。**当前无冲突。**
- **fail closed（§1.2）**：`state/permissions_grants_requests.rs::expire_pending_requests`
  在启动时把遗留 pending 一律标 `timeout`；`permission/grants.rs::with_store` 调用它并落审计。
- **超时不产生抑制（§1.3）**：超时与拒绝都**不**写 `permission_grants`，内存镜像同样不动，
  所以同一 scope 下一轮能以新 `requestId` 重新询问。回归测试：
  `state/test_permission_requests.rs::timeout_resolution_allows_requeue_without_grant`。
  W27 前的问题是工具层把超时**说成**「用户拒绝了此操作」，模型据此不会再问——已改为分开两档文案
  （`tools/auth.rs::denied`，测试 `tools::auth::tests`）。
- **数值控件（§3）**：W27 已按「可键入优先」落地——治理设置数值项为
  `− [可键入框] +` + 档位预设（`ui/app/settings_numeric.rs`），**未引 Slider、零新增依赖**；
  档位按设置项语义登记（未登记的键不臆造），非法输入回退当前值、越界夹到边界，
  范围与默认值的唯一真值仍在 `apiarist_core::settings`（三项 `min` 为 1 / 7 / 1，**0 不是「关闭」**）。
  小范围低精度的滑杆本仓没有，也不需要。

## 6. 待办（本文只记账，不在本轮做）

- **跨会话待批收件箱 + 未批计数**（对标 §1.1 的 approval inbox）：本仓 `permission/requests`
  已是跨会话的库内事实，缺的是聚合入口与角标。**本期不做**，在 checklist 新开条目挂账。
- 风险词等级（`Low/Medium/High/Critical`）依赖「操作风险分级」这一尚无定义的前置，暂不立项。
