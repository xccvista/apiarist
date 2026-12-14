# apiarist

**在自己的电脑上，把一次对话变成可追踪、可干预、可验收的项目任务。** apiarist 是面向单个用户的原生桌面 Agent 工作台，也可只用命令行。Rust 内核管理项目、会话、工具授权与审计；GPUI 界面和 CLI 连接同一个内核。

例如，为一个项目整理一组文档：先选择项目和模型，在会话里确定范围；把互不依赖的校对工作交给编排，在收件箱处理需要人工判断的事项；最后核对文件、知识来源和审计事件。**任务通过模型核对不代表内容正确，审批通过也不代表动作成功。**

- **当前产品**：[原生界面说明](docs/requirements/ui-specification.md) · [架构与边界](docs/architecture.md) · [使用与排障](docs/operations.md)
- **下一版设计**：[V2 交互稿](docs/design/apiarist-ui-v2.html)（下载或在本地浏览器打开） · [交互与验收要求](docs/requirements/ui-v2-contract.md)。网页是演示，不是产品前端，也不是发布清单。
- **参与开发**：[需求和开发指南](docs/requirements/development-guide.md) · [协作指南](CONTRIBUTING.md) · [文档地图](docs/README.md) · [集成指南](docs/integration/README.md)

## 1. 私下配置模型

apiarist 不附带模型或推理引擎。准备一个 OpenAI 兼容服务（同机、局域网或云端），将下面的示例保存为**仓库外**的 `apiarist.toml`。替换服务根路径，不要在末尾加 `/models`。仓库里的 [示例配置](apiarist.toml) 不是你的个人配置。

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

## 3. 许可证

[Apache-2.0](LICENSE) © 2026 apiarist contributors。
