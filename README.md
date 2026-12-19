# apiarist

**在自己的电脑上，把一次对话变成可追踪、可干预、可验收的项目任务。** apiarist 是面向单个用户的原生桌面 Agent 工作台，也可只用命令行。Rust 内核管理项目、会话、工具授权与审计；GPUI 界面和 CLI 连接同一个内核。

例如，为一个项目整理一组文档：先选择项目和模型，在会话里确定范围；把互不依赖的校对工作交给编排，在收件箱处理需要人工判断的事项；最后核对文件、知识来源和审计事件。**任务通过模型核对不代表内容正确，审批通过也不代表动作成功。**

- **当前产品**：[原生界面说明](docs/requirements/ui-specification.md) · [架构与边界](docs/architecture.md) · [使用与排障](docs/operations.md)
- **设计与交接**：[UI 交互稿 V2.20](docs/design/apiarist-ui-v2.20.html) · [图文说明](docs/requirements/ui-v2.20.md) · [开发交接](docs/requirements/ui-v2-handoff.md)。交互稿使用演示数据，下载后用浏览器打开。
- **参与开发**：[需求和开发指南](docs/requirements/development-guide.md) · [协作指南](CONTRIBUTING.md) · [文档地图](docs/README.md) · [集成指南](docs/integration/README.md)
- **变更与决策**：[变更文档索引](docs/changes/README.md) · [决策记录（ADR）](docs/decisions/)

> **给 AI / Agent**：修改本仓前先读 [AGENTS.md](AGENTS.md)；外部 Agent 使用 apiarist 时按需加载 [apiarist-usage skill](.agents/skills/apiarist-usage/SKILL.md)；本地模型派发读取 [apiarist-local-model-delegation skill](.agents/skills/apiarist-local-model-delegation/SKILL.md)；完整功能与文档入口见 §3。

## 1. 私下配置模型

apiarist 不附带模型或推理引擎。准备一个 OpenAI 兼容服务（同机、局域网或云端），将下面的示例保存为**仓库外**的 `apiarist.toml`。替换服务根路径，不要在末尾加 `/models`。仓库里的 [示例配置](apiarist.toml) 不是你的个人配置，不要直接复制为默认值。

```toml
[[provider]]
name = "my-service"
base_url = "http://127.0.0.1:8000/v1"
default = true
# 需要鉴权时取消下一行注释，并为启动内核的进程设置相应环境变量
# api_key = "env:APIARIST_API_KEY"
```

模型清单可由服务返回。先设置 `APIARIST_CONFIG` 指向存在的私有文件，再启动内核；换配置需要重启内核。不要提交配置副本、密钥、数据目录、完整对话或连接令牌。**本地运行不等于离线**：传给模型的上下文会发往所选端点。脚本和 MCP 可能访问工作目录之外的资源；授权和 Git 分支隔离都不是 [OS 沙箱](docs/security.md)。

## 2. 构建和启动

已有二进制时跳过构建，把 `apiarist` 和 `apiarist-view` 放在同一目录。源码构建从仓库根执行，以下示例假设已将配置保存到相应路径。

### Windows x64（MSVC）

安装 Git for Windows、Visual Studio 2022 Build Tools 的「使用 C++ 的桌面开发」（MSVC x64、Windows SDK），以及 rustup 稳定版 `x86_64-pc-windows-msvc` 工具链。重新构建前关闭占用两个 exe 的程序。

```powershell
$env:APIARIST_CONFIG = "$env:LOCALAPPDATA\apiarist\apiarist.toml"
.\scripts\build.bat          # 优化构建用 .\scripts\build.bat release
.\dist\apiarist-view.exe
```

### Ubuntu 26.04

准备稳定版 Rust、原生编译工具和 GPUI 所需系统库；桌面运行还需图形环境、Vulkan 驱动和中文字体。

```bash
export APIARIST_CONFIG="$HOME/.apiarist/apiarist.toml"
bash scripts/build.sh       # 优化构建用 bash scripts/build.sh release
./dist/apiarist-view
```

### 确认能用

桌面版会启动内核；正常关窗时只关闭它自己启动的内核。如需退出 GUI 后任务继续运行，先在单独终端运行 `apiarist serve`，保持该进程存活。以下命令在另一个终端的 `dist` 目录运行；Windows 可用 `.\apiarist.exe` 代替 `./apiarist`。

```sh
./apiarist model list
./apiarist model check
./apiarist project list
./apiarist session list
./apiarist chat "请只回复：已连接"
```

端点在线、文本生成成功、工具调用可用是三项不同的检查。找不到模型或连接不上时，按[运行手册](docs/operations.md)先检查启动进程、配置和数据目录。

## 3. 功能与使用文档指引

> 每项能力的当前实现状态、目标差异与需求编号以[开发需求指南](docs/requirements/development-guide.md)和[原生界面基线](docs/requirements/ui-specification.md)为准；本表只做功能入口导航。完整文档分流见[文档地图](docs/README.md)。

| 功能 | 能做什么 | 使用 / 设计文档 |
|---|---|---|
| 安装、配置与排障 | 私有模型配置、构建启动、数据根与便携运行、CLI 操作、常见故障 | 本文 §1–2 · [使用与排障](docs/operations.md) · [CLI 操作](docs/design/tech/09-cli-and-operations.md) |
| 产品定位与边界 | 做什么、不做什么、用户裁定与非目标 | [产品定义与边界](docs/product.md) |
| 原生桌面与交互 | 工作台外壳、会话、项目、知识、编排、收件箱等原生界面；V2.20 交互稿与开发目标 | [原生界面基线](docs/requirements/ui-specification.md) · [V2.20 图文说明](docs/requirements/ui-v2.20.md)（[交互稿](docs/design/apiarist-ui-v2.20.html)）· [V2 契约](docs/requirements/ui-v2-contract.md) · [新会话交接](docs/requirements/ui-v2-handoff.md) |
| 会话、模型与上下文 | 会话与对话、模型探活与切换、上下文与重试、授权记忆、回滚与分叉 | [开发需求指南（SESS / MODEL）](docs/requirements/development-guide.md) · [会话与上下文](docs/design/tech/14-conversation-domain.md) · [原生界面基线](docs/requirements/ui-specification.md) |
| 项目、行业包与需求链路 | 行业包与修订、项目实例、需求链路八段、检查工具与追溯 | [开发需求指南（IND）](docs/requirements/development-guide.md) · [端到端流程](docs/design/tech/10-business-flows.md) · [原生界面基线](docs/requirements/ui-specification.md) |
| 任务编排 | scope / DAG、角色与模型路由、定时作业、暂停/接管/人工答题、事件与重试、worktree 隔离 | [集成指南 §3](docs/integration/README.md) · [编排与事件](docs/design/tech/15-orchestration-domain.md) · [编排粒度规范](docs/design/orch-task-granularity-spec.md) · [worker 执行规范](docs/design/worker-execution-spec.md) · [worktree 协作规范](docs/design/worktree-collab-spec.md) |
| 本地模型派发 | 难度识别、G1–G7 粒度闸门、角色/模型路由、DAG 同级波次单模型并发与失败诊断 | [apiarist-local-model-delegation skill](.agents/skills/apiarist-local-model-delegation/SKILL.md) · [委派提示词](docs/design/local-model-delegation-prompt.md) · [协作指南 §3](CONTRIBUTING.md) |
| 知识投影与 Spec | 当前知识树、Spec 源文档与只读快照、W1 裁决、来源追溯、知识候选 | [当前知识树裁定](docs/decisions/0024-knowledge-current-tree.md) · [W1 知识裁决](docs/decisions/0021-knowledge-verdict-w1.md) · [当前知识树开发流程](docs/design/tech/18-knowledge-current-tree.md) · [K01 工程决策](docs/design/tech/19-knowledge-k01.md) |
| 资产、归档、收件箱与审计 | 会话工作区与资产账本、软删除与回收区、审批收件箱、归档恢复、审计导出与 hash 链校验 | [安全基线](docs/security.md) · [开发需求指南（ASSET / GOV）](docs/requirements/development-guide.md) · [权限与风险](docs/design/tech/06-permission-security.md) |
| 能力中心与扩展 | Skill / 插件 / MCP 工具、声明式贡献点与权限边界 | [插件与能力边界](docs/plugin-and-capability-boundary.md) · [工具与 MCP](docs/design/tech/07-tools-and-mcp.md) · [决策记录](docs/decisions/) |
| 外部 Agent 与集成 | CLI 透传、WebSocket、Rust 库、受控 MCP stdio / CLI JSON 10 工具、策略与知识授权 | [集成指南](docs/integration/README.md) · [apiarist-usage skill](.agents/skills/apiarist-usage/SKILL.md) · [外部 Agent 使用说明](docs/design/agent-service-usage.md) · [MCP 接入](docs/design/agent-service-mcp.md) · [工具契约](docs/design/agent-service-contract.md) · [交接包](docs/handoff/agent-service/README.md) · [策略示例](docs/examples/agent-service.toml) |
| 架构、协议与数据 | 分层、线协议、数据契约、安全边界与技术分册；机器可读集成清单 | [架构基线](docs/architecture.md) · [技术分册索引](docs/design/tech/README.md) · [协议与 API](docs/design/tech/03-protocol-api.md) · [数据模型与存储](docs/design/tech/05-data-model-storage.md) · [集成 manifest](docs/integration/manifest.json) |
| 开发协作与测试 | 仓内红线、协作流程、Rust 测试规范、开发 worktree 隔离、文档门禁 | [AGENTS.md](AGENTS.md) · [协作指南](CONTRIBUTING.md) · [Rust 测试规范](docs/design/rust-test-authoring-spec.md) · [开发隔离规范](docs/design/git-worktree-isolation-spec.md) · [文档地图](docs/README.md) |
| 变更与决策 | 变更文档索引、改判直达、历史演进与全部 ADR | [变更文档索引](docs/changes/README.md) · [决策记录](docs/decisions/) |

## 4. 许可证

[Apache-2.0](LICENSE) © 2026 apiarist contributors。
