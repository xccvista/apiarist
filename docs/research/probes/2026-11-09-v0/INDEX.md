# V0 实机证据包 · apiarist 最简版本

日期：2026-11-09 · 对象：本仓库 `crates/apiarist-core` + `crates/apiarist-cli`（自研代码，**非** goose 源码）
对应需求：[v0-baseline.md](../../../v0-baseline.md) · 复现脚本：`scripts/run-v0-scenarios.sh`

状态：本文件是 `FACT` 索引，**不新增任何 `USER` 裁定**，也不改动既有 `DESIGN` 结论。
证据等级 `A`：本机可回读的一手运行输出与库读数。截图/判读为 `C` 级；不能回读的一律留在 `UNKNOWN`。

---

## 1. 这一包证明了什么

**一句话：apiarist 的第一个可运行版本已经存在，且三个 V0 验收场景在真实模型上跑通了。**

此前仓库只有规格文档（`docs/blueprint.md`、`docs/v0-baseline.md`），没有产品代码。本包是「文档 → 代码 → 实机」的第一次闭环证据，对应 [evidence.md](../../evidence.md) 的核心纪律：**文档一致 ≠ 能力证明**。

与 2026-11-08 的 goose 摸底包的区别：

| | goose 摸底包 | 本包 |
|---|---|---|
| 对象 | 上游只读快照 | 自研代码 |
| 结论性质 | 「上游有什么 / 缺什么」 | 「我们自己的 V0 能不能立住」 |
| 是否进产品路径 | 否，仅作参照 | **是**，代码即产品 |

---

## 2. 目录

- `artifacts/scenario-transcript.md` — **三个场景的逐字输出** + 「观察到的事实与限制」如实登记表（6 条）
- `artifacts/model-management.txt` — 模型端点列表与连通性校验输出
- `artifacts/errors.txt` — 错误矩阵抽样（4 类）
- `artifacts/session-list-after-restart.txt` — 内核重启后的会话列表
- `artifacts/db-readout.json` — 状态库实读快照（4 表 + 8 条消息 + usage + 明文密钥扫描结果）
- `artifacts/graceful-exit-ctrlc-probe.md` — 优雅退出（Ctrl-C）触发实验与 **A/B/C 夹具对照**（结论：夹具失效，非产品缺陷）

复现：`bash scripts/run-v0-scenarios.sh`（可用 `BASE_URL` / `MODEL` 覆盖端点与模型）。

---

## 3. 可回读的 FACT 清单

| # | 结论 | 等级 | 证据 |
|---|---|---|---|
| V1 | **S1 首次对话通过**：新建会话 → 首轮流式回复 → 消息落库 → 会话出现在列表。端到端 2.175s | `FACT/A` | `scenario-transcript.md` §S1 |
| V2 | **S2 换模型继续通过**：切换端点后续聊，模型正确复述上一轮提问（"你刚才问的是如何用一句话说明 Rust 的所有权规则"），证明历史进入上下文 | `FACT/A` | `scenario-transcript.md` §S2 |
| V3 | **S3 重启续聊通过**：内核重启后会话列表、历史消息（6 条）、第三轮续聊全部正常，历史上下文完整 | `FACT/A` | `scenario-transcript.md` §S3、`session-list-after-restart.txt` |
| V4 | **单实例生效**：重复启动内核被拒并回报已有实例端口与 pid | `FACT/A` | `errors.txt` |
| V5 | **凭证不落明文**：带密钥端点在库内只留 `api_key_ref`；全库明文密钥扫描**零命中** | `FACT/A` | `db-readout.json`（`plaintext_secret_hits: []`） |
| V6 | **模型清单来自服务端**：`_apiarist/model/check` 返回真实 `/v1/models` 结果（1 个模型 `radiance`） | `FACT/A` | `model-management.txt` |
| V7 | **切换模型做校验**：切到不在清单内的模型被拒并列出可用模型 | `FACT/A` | `errors.txt` |
| V8 | **状态库结构符合设计**：4 张业务表 + `schema_version=1`；消息含 `usage_json`（token 计数落库） | `FACT/A` | `db-readout.json` |
| V9 | **流式是真流式**：CLI 逐块显示而非等完整响应 | `FACT/A` | `scenario-transcript.md` §S1 |
| V10 | **内核未启动时 CLI 给可读提示**，不是裸连接错误 | `FACT/A` | `errors.txt` |
| V11 | **第 4 轮上下文仍完整**：模型正确数出「三轮」，与前 3 轮提问一致 | `FACT/A` | `scenario-transcript.md` §S4 |

---

## 4. 错误矩阵抽样（对照 [v0-baseline.md](../../../v0-baseline.md) §5）

已实测的 4 类：

| 场景 | 实际输出 |
|---|---|
| 模型不在清单内 | `Error: 模型 no-such-model 不在端点 内网 llama.cpp 的清单内（可用：radiance）` |
| 端点不存在 | `Error: 模型端点不存在: no-such-endpoint` |
| 单实例冲突 | `Error: 已有内核实例在运行（端口 51696，pid 19068）；如需重启请先结束该进程` |
| 内核未启动 | CLI 提示内核未运行 / 无法连接（未产生堆栈） |

**未实测**（代码路径存在，但本机无触发条件）：限流 429、上游 5xx、上下文超长 400、流中途断、SQLite 错误。

---

## 5. 仍 UNKNOWN（不得写成能力）

| # | 项 | 说明 |
|---|---|---|
| U1 | 内存曲线 | 本轮只验功能，未采集固定负载下的进程内存（对应 I-07，P1） |
| U2 | 上下文上限触发 | 上限设为 40 条，三轮对话远未触发，截断策略未经实测 |
| U3 | 优雅退出 | Ctrl-C 路径**仍 UNKNOWN**：自动化投递 Ctrl-C 事件（`GenerateConsoleCtrlEvent`）**连纯 Python 基准进程都杀不掉**，属夹具失效，不能据此判定 apiarist 有缺陷；需真实交互式终端手按一次 |
| U4 | 不同模型的回答差异 | S2 的两个端点指向**同一台服务、同一模型**，切换**链路**已验证，**模型间差异未验证** |
| U5 | 多客户端并发 | 协议允许多 CLI 连同一内核，但并发行为未实测 |
| U6 | 非 OpenAI 兼容协议 | V0 只做 OpenAI 兼容，其他协议是 V4 范围 |
| U7 | 上游端点故障注入 | 本机端点稳定，未做故障注入测试 |

---

## 6. 如实登记的已知限制

| # | 限制 | 影响 | 计划 |
|---|---|---|---|
| L1 | 服务端把思考过程放在 `reasoning_content`，V0 **将其与正文合并**落库与显示 | 落库的 assistant 消息混入思考文本；未来做「思考折叠」时数据已污染 | V1 拆分为独立字段，区分「用户可见 / 模型可见」 |
| L2 | 强杀内核后 `endpoint.json` 残留 | 需靠端口探测判定旧实例已死 | 优雅退出时清理 + 启动时自愈（V1） |
| L3 | 状态库尚无迁移框架，只有一个 `schema_version` 常量 | 后续表结构变更需手工处理 | V1 引入版本化迁移 |
| L4 | **Windows 上无 SIGTERM 等价路径**，优雅退出只依赖 Ctrl-C | 托盘退出 / 服务管理器停止 / `taskkill` 场景无可靠停机手段 | V1 补**跨平台停机端点**（WS 控制消息或 `POST /shutdown`） |

---

## 7. 这轮**没有**证明的事（防止过度解读）

- **没有**证明 apiarist 具备写文件能力。V0 一个字节都不写用户文件，治理层（写面收敛 / 仲裁 / 资产生命周期）全部未动。
- **没有**证明多模型切换在**真实不同模型**上有效（见 U4）。
- **没有**证明性能、并发、稳定性。V0 是功能验证，不是压测。
- **没有**推翻任何既有 `UNKNOWN`。本包新增的是 apiarist 自身的 `FACT`，与 goose 快照的事实互不覆盖。

---

## 8. 与既有文档的关系

- [v0-baseline.md](../../../v0-baseline.md) §9 的 6 项待确认中，**第 2（状态库）、第 3（客户端形态）、第 4（凭证存储）已被实现选择覆盖**并回填；第 1、5、6 已按建议实现，仍待用户追认。
- [blueprint.md](../../../blueprint.md) 的 66 项功能清单中，V0 只落地了 `K`（部分）、`M`（模型侧）、`X`（端点）、`S/会话` 四块；其余 60+ 项仍在蓝图阶段。
- 与 2026-11-08 goose 摸底包的关系：goose 提供了「上游 ACP 兼容子集」的方法命名参照与「上游缺什么」的价值空位清单；**本包的代码不是 goose 的移植**，是自研实现。
