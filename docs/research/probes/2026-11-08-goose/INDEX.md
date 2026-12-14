# 本机实机摸底证据包 · goose 1.58.0

日期：2026-11-08 · 对象：`reference/goose`（只读上游源码快照，非 apiarist 源码、非 fork）

状态：本文件是 `FACT` 索引，**不新增任何 `USER` 裁定，也不改动既有 `DESIGN` 结论**。
证据等级 `A`：本机可回读的一手运行输出或源码。所有结论均可在本目录回读；不能回读的一律留在 `UNKNOWN`。

## 为什么有这个目录

本次摸底产生约 10 GB 构建产物与约 366 KB 结论性证据。前者可重建、已清理；后者若留在被 `.gitignore` 忽略的 `tmp/`，会被一次「清理临时文件」连同成果一起抹掉。按 README 第 3 条边界，写进文档的 `FACT` 必须能在本机回读——**证据不可持久，等于这轮实测在文档层面没有发生**。

这正是 ADR 0004 的现场案例：探查产物默认处于 `scratch`，需要显式升级为 `artifact` 才不会丢失。本目录就是这次升级的结果（落盘位置属 `DESIGN` 层选择，非产品裁定）。

> 值得记录的缺口：ADR 0004 第 4.1 节规定了「会话结束默认全留」与引用信号自动升级，但**没有规定「谁把探查结论从原始日志升级成 artifact」的触发条件**。本次升级是人工完成的。平台侧若要用强制机制覆盖这一环，需要补一条触发规则。

## 目录

- `PROBE-REPORT.txt` — 综合报告（0–10 节，含 `FACT` / `UNKNOWN` / `ADAPT` 分类）
- `artifacts/*.py` — 探测脚本：离线 CLI、ACP stdio、HTTP/WS、真实模型
- `artifacts/*.log` — 原始运行输出。其中 `inspect_strata_session.log` 是**中途快照**（2 会话 / 8 消息 / 3 条 ledger），`inspect_strata_session_final.log` 是同一只读脚本在全部测试结束后的**最终快照**（3 / 13 / 5）；计数一律以最终快照为准，旧日志保留用于说明 toolRequest / toolResponse 字段结构。
- `artifacts/*.json` / `*.jsonl` — 结构化结果；`strata_acp_stream.jsonl` 为 173 帧 ACP 原始 JSON-RPC
- `artifacts/probe-out/` — 内置 MCP 工具清单与任意路径写入用例
- `artifacts/{Cargo.toml, rust-toolchain.toml, cargo-config.toml, strata-config.yaml}` — 构建适配与模型服务配置

复现提示：脚本顶部硬编码了本机绝对路径（`D:\codes\apiarist\tmp\...`），迁移后需先改这些常量。日志含本机路径与内网测试端点，**不含真实凭据**；API key 与 serve secret 均为探测用假值。

## 可回读的 FACT 清单

| # | 结论 | 证据 |
|---|---|---|
| F1 | `rustc`/`cargo` 1.99.0 + VS2022 Community 14.44.35207 + SDK 10.0.26100.0 真实编译出 `goose.exe` 1.58.0 | `build-attempt4.log`、`rust-toolchain.toml` |
| F2 | 构建在隔离副本完成；只读快照零改动，`git status` 为空，`reference/goose/target` 不存在 | `PROBE-REPORT.txt` 第 1 节 |
| F3 | CLI 18 个顶层子命令；`doctor` / `session` / `skills` / `recipe` / `schedule` / `mcp-probe` 等离线可运行 | `cli_probe.log`、`cli_probe_results.json` |
| F4 | ACP stdio `initialize` 能力集；无 `GOOSE_PROVIDER` 时 `session/new` 返回 `-32603` | `acp_probe.log` |
| F5 | 假 provider 下 `session/new` / `load` / `list` / `set_mode` / `set_config_option` / `close` / `delete` 运行时可用；默认 `mode=auto` | `acp_probe_fake.log`、`acp_methods.log` |
| F6 | `goose serve`：token 认证只挂 `/acp`；`/health`、`/status` 无认证且 CORS `*`；不带 Origin 的 WS 绕过 origin 校验，恶意 Origin `403`，`--allowed-origin "*"` 被拒 | `serve_probe.log` |
| F7 | 内置 MCP 4 server / 16 工具；`docx_tool` 按调用方给定的任意绝对路径写入成功 | `probe-out/*.json`、`probe-out/write_docx.json` |
| F8 | sqlite 会话资产：`mcp-probe` 留下 `hidden` 会话且 `session list` 不显示；超时 prompt 仍持久化用户消息 | `PROBE-REPORT.txt` 第 3 节、`acp_probe_fake.log` |
| F9 | 真实远端模型（OpenAI-compatible `/v1`，模型 `radiance`）：`goose run --text` 返回 `PONG`，exit 0，12.864s | `strata_run1.log`、`strata-config.yaml` |
| F10 | ACP + 真实模型 + 工具调用端到端跑通：`shell · dir /b` → 两次 `live_output` → `completed(exit_code=0)` → 最终答复 `alpha.txt\nbeta.txt`；**`INBOUND SERVER REQUESTS: 0`，默认 `auto` 全程无审批请求** | `strata_acp_probe.log`、`strata_acp_stream.jsonl` |
| F11 | 只读 prompt 执行后工作区未被改动；sqlite 中 toolRequest 带 `goose.pre_hook_allowed=true`，toolResponse `exit_code=0` | `strata_acp_probe.log`、`inspect_strata_session.log` |
| F12 | 3 次真实模型调用留下 3 个会话、13 条 messages、**5 条 usage_ledger**，全部 `goose_mode=auto`，默认不清理 | `inspect_strata_session_final.log`（最终快照）；`inspect_strata_session.log`（中途快照：2 / 8 / 3） |

## 仅为构建适配，不是上游能力（`ADAPT`）

- 本机代理阻断 github，隔离副本移除 `[patch.crates-io] cudaforge` git rev，改走 registry 同版本 `0.1.6`；只读快照未改。
- crates.io sparse index 慢，隔离副本 `.cargo/config.toml` 加 rsproxy 镜像。
- `sys-info 0.9.1` build script 首跑挂起，终止后重跑通过；备用纯 Rust stub **未启用**，最终产物是完整真实 goose 代码。
- 使用 `--no-default-features --features portable-default` 裁剪。因此 `update` / `local-models` 子命令不存在是**裁剪结果，不代表上游没有**。

## 仍 UNKNOWN（不得写成能力）

- 全量 default features（llama.cpp / cmake / sigstore / roaming）与 Electron 桌面的可构建性。
- ACP 会话内「越界写入」是否受 root set / `permission.yaml` / OS 沙箱约束（本次只执行只读命令）；任意绝对路径写入仅在 MCP 直连链路实测。
- `approve` / `smart_approve` / `chat` 模式下审批请求的真实行为。
- 长会话、多轮工具调用、并发、中断恢复、性能与内存曲线。
- 快照对应的上游 commit / tag（快照无 git 历史）。
- 内网模型服务的能力上限；非 OpenAI 协议 provider 的适配。

## 与既有文档的关系

- `../../upstream.md` 第 7 节「上游 ACP server 在真实运行下的认证与边界行为（未运行、未实测）」→ 已由 F6 闭环，可升 `FACT/A`。
- `../../evidence.md` 第 9 节「Windows 上 MSVC / Windows SDK / Rust toolchain 的实际构建链」→ 已由 F1 闭环；但**这只证明这份 goose 快照可构建，不证明 apiarist 自身的 Slint / wgpu / windows-rs 依赖链可构建**。
- ADR 0004 的 D1（写入收敛）、D4（平台侧强制）可在 F7、F10、F12 找到对照反例。这些是 goose 的行为，不是 apiarist 的能力，也不构成 apiarist 的设计依据。

> 上述两处既有索引文档本包**未修改**，待单独更新。
