# 上游参考：goose 快照登记、引用纪律与许可边界

日期：2026-11-07 · 状态：本机实测 `FACT`（等级 A，除标注外）+ 用户裁定 `USER` + 设计 `DESIGN`。标记体系见 [README](../../README.md)。

> 定位（[ADR 0003](../decisions/0003-native-gui-and-reference-only.md) D1）：`reference/goose` 是**只读源码参考快照**，不是 apiarist 代码、不是 fork、不是事实权威。apiarist 内核与视图自研。

> **交叉引用（2026-11-09）**：第 6 节的 `wgpu / Slint 相关依赖` 与 UNKNOWN 条目是 [ADR 0005](../decisions/0005-ui-framework-gpui-kit.md) 改判前的快照，**不改其既有结论**；当前视图框架为 GPUI + GPUI Kit，构建链实测门槛见 ADR 0005 的 G1。

## 1. 快照登记（本机实测，`FACT/A`）

| 项 | 读数 |
|---|---|
| 路径 | `reference/goose`（目录名按用户要求纠正为正确拼写的「外部参考」；被 `.gitignore` 的 `/reference/` 忽略，不入库） |
| 体积 / 文件数 | **353 MB / 2,547 文件** |
| git 历史 | **无 `.git` 目录**，仅有 `.gitattributes` / `.github/` / `.gitignore`；用户已主动去掉历史 |
| 上游 commit / tag / 获取方式 | **`UNKNOWN`**：无 git 元数据，无法验证。早期文档出现过的基线 SHA 属于另一上下文，**不得**当作本快照的 commit |
| 文件时间 | 快照内文件为 2026-11-07 11:03；放入本工作区为同日 22:55 |
| 体积构成 | `documentation/` **313 MB**（blog 163 MB、static 111 MB、docs 38 MB；282 个媒体文件，最大单个 19.8 MB mp4）；`crates/` **27 MB**（615 个 `.rs`、15 个 crate）；`ui/` 12 MB（其中 Electron `ui/desktop` 11 MB） |
| 顶层杂项 | 16 份 md（治理、构建、发布、I18N、RISC-V、Docker、Linux 等），另有 `flake.nix`、`oidc-proxy/`、`evals/`、`buzz/`、`workflow_recipes/`、`services/`、`download_cli.ps1`、`test_acp_client.py` |
| 构建残留 | 无 `target/`、无 `node_modules` |
| workspace | `Cargo.toml`：edition 2021、workspace version `1.58.0`、`rust-version 1.94.1`、license `Apache-2.0`、repository `aaif-goose/goose` |
| 工具链 | `rust-toolchain.toml` 钉 Rust `1.99.0` |
| 协议依赖 | `agent-client-protocol` / `-http` `2.2.0`、`agent-client-protocol-schema` `=1.9.1`、`rmcp` `3.4.1` |
| 许可 | `LICENSE` 存在，Apache-2.0，第 189 行 `Copyright 2024 Block, Inc.` |

> 上述 `1.58.0` / `1.94.1` / `1.99.0` 等是**上游快照的读数**，不是 apiarist 的工具链或依赖约定，不得直接抄用。

## 2. 引用纪律（`USER` + `DESIGN`）

「什么都往里面放」在这份快照里是字面事实，也是**上下文污染的高风险来源**，必须按纪律引用：

- **禁止整目录读入 apiarist 上下文**。快照根目录自带 `AGENTS.md`（6.2 KB，上游贡献者指令：issue 必须处于 `Ready`、PR 必须链接 issue、不再向 `servers.json` 添加条目等）与 `CLAUDE.md`（内容仅 `@AGENTS.md`）。这些是**上游项目的行为规范**，与 apiarist 无关；让 agent 读进去会重演此前清理掉的污染。
- **只读白名单**（按需）：`crates/goose/src/acp/**`、`crates/goose/src/providers/**`、`crates/goose/src/permission/**`（若存在）、`Cargo.toml`、`LICENSE`、`rust-toolchain.toml`。
- **禁止作为上下文来源**：`AGENTS.md`、`CLAUDE.md`、`.github/**`、`documentation/**`、`CONTRIBUTING.md`、`GOVERNANCE.md`、`CODE_OF_CONDUCT.md`、`I18N.md`、`SECURITY.md`、`MERGE_FIXES.md`、`README.md` 等治理与文档材料，以及 `ui/desktop/**`、`crates/goose-local-inference/**`。
- `crates/goose-local-inference/`（llama.cpp / MLX / HuggingFace 后端）与 `U4`（仅远端模型、本机不部署推理）**直接冲突**，不借鉴。
- **不回写**：不修改、不整理、不格式化该快照；不把它的状态、版本、任务或贡献流程当作 apiarist 当前事实。
- 任何从快照得出的 `FACT`，必须能在白名单路径回读，并在文档中写明路径与行号级别出处；查不到就写 `UNKNOWN`。
- 无 git 历史的代价：无法验证 commit、无法 diff 追踪、无法同步上游安全更新。因此**不在此快照上建立任何「固定基线」表述**。

## 3. 复核到的源码事实（`FACT/A`）

以下均在 `reference/goose` 上现场复核，仅作**实现参考**，不是 apiarist 的已有能力：

- `crates/goose/src/acp/server/custom_dispatch.rs` 存在；`#[custom_method]` 出现 118 处、`#[custom_methods]` 2 处 → 上游确有自定义方法分发机制，可供设计借鉴，但 apiarist 自研实现。
- `crates/goose/src/acp/transport/mod.rs:28`：`AcpOriginPolicy` 是 **`struct`**（`exact_origins` + `allow_loopback`）+ `loopback()` / `exact()` 方法，不是枚举。浏览器形态否决后，Origin/CORS 策略不再是 apiarist 的控制面。
- `crates/goose/src/acp/provider.rs:4408` 与 `crates/goose/src/providers/codex.rs:92-93`：`GooseMode::Auto` ↔ `--yolo`，注释明确是 `--dangerously-bypass-approvals-and-sandbox` 的简写 → 上游可绕过批准与沙箱，apiarist 不继承该模式。
- `crates/` 内未检索到 `fs/read_text_file` 实现，与「该方法属 ACP Client 侧职责」一致 → 逻辑 Client 需自研。
- 依赖已具备 axum（ws）、tokio 等；这只是上游的依赖现状，不构成 apiarist 选型结论。

## 4. 用户一手观察（`C` 级，不作结论）

用户实际安装过上游 goose，在**连接本地模型服务**的第一步即无法连通使用，未进入正常会话；并评价上游「bug 一大堆」「与期望的工作台差异明显」。这是无版本、日志与复现步骤的单次体验，仅作为「不整棵复用上游」的用户依据之一，**不得**外推为上游整体缺陷率、某组件的 bug 结论，或与任何基准数字相减。

> 可核实的另一点：615 个 `.rs` 中有 61 处 `TODO/FIXME/HACK/XXX/todo!/unimplemented!`。**TODO 计数不等于 bug 数**，不作为质量证据。

## 5. 许可边界（`FACT/A` + `DESIGN`）

| 行为 | 义务 |
|---|---|
| 阅读源码、借鉴思路、参考协议规范 | 无许可义务 |
| 复制 / 改编源码文件进 apiarist | Apache-2.0 §4：保留 LICENSE 全文、版权声明、修改声明、NOTICE（如有），逐文件记录来源与改动 |
| 使用上游名称、商标、图标对外分发 | 商标细则 `UNKNOWN`，需单独确认 |
| fork 治理（upstream remote、定期同步、修改追踪） | **不适用**：按 ADR 0003 不建立 fork |

## 6. Windows 实现环境（`USER` + `UNKNOWN`）

- 用户裁定目标仅当前 **Windows**，**不考虑 WSL2**（ADR 0003 D4）。原 WSL2 + Hermit 的 `scripts/setup-goose-dev.sh` 已删除；上游的 `source ./bin/activate-hermit`、`cargo build` → `target/debug/goose`、`just run-ui`（Electron 桌面）等流程**不再适用于 apiarist**，也不作为开发指引。
- apiarist 自身需要 MSVC 工具链、Windows SDK、Rust toolchain、wgpu / Slint 相关依赖；具体版本与实际可构建性均为 `UNKNOWN`，待实现阶段在目标 Windows 上实测。
- 上游 `Justfile` 中的 Windows recipes 仅说明上游有原生 Windows 构建路径，**不构成 apiarist 的环境结论**。

## 7. UNKNOWN

- 本快照对应的上游 commit / tag / 发布日期、与上游当前 HEAD 的差异。
- 上游 ACP server 在真实运行下的认证与边界行为（未运行、未实测）。
- apiarist 在 Windows 上的完整构建链、Slint 中文 IME、wgpu adapter 选择。
- 上游许可之外是否还有第三方资产（媒体、字体、图标）随复制引入的义务。

## 8. 关联

[architecture.md](../architecture.md) · [security.md](../security.md) · [evidence.md](evidence.md) · [ADR 0002](../decisions/0002-host-and-protocol.md) · [ADR 0003](../decisions/0003-native-gui-and-reference-only.md)
