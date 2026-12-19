# 使用与排障

先完成[配置与构建](../README.md)。下文假定 `apiarist` 在 PATH；也可用 `dist` 下的完整路径。命令示例里的尖括号需替换为查询返回的 ID。

## 启动方式与存储

| 情形 | 动作 | 检查 |
|---|---|---|
| 临时桌面 | 启动 `apiarist-view`，两个二进制放在一起 | 正常退出时只关自拉的内核 |
| 长任务或脚本 | 先在独立终端运行 `apiarist serve`，再打开 GUI / CLI | GUI 退出后 `apiarist session list` 仍能连接；停机前先核对活跃任务 |
| 独立试验 | 在启动前指定新的私有 `APIARIST_DATA_DIR`、`APIARIST_CONFIG`；各终端保持一致 | `project list` 与 `model list` 符合预期；不得用真实项目验证删除、审批和恢复 |
| Linux 便携 | `bash scripts/package.sh` 生成归档和校验文件；同名组装目录会被清空重建，不能用作运行目录。检查包内配置已脱敏并核对 LICENSE | 可执行文件旁有 `APIARIST_PORTABLE`，目录可写，数据落 `data/` |

数据根优先级：显式 `APIARIST_DATA_DIR` → 便携标记 → Windows `%LOCALAPPDATA%\apiarist` 或 Linux `~/.apiarist`。不要让多个内核同时写同一数据根。连接信息含令牌，Windows 注意继承 ACL，Linux 注意私有权限；不要放到共享盘或提交到 Git。

**配置位置与数据位置不同。** 先查 `APIARIST_CONFIG`，普通模式还会从当前目录、可执行文件目录向上搜寻，再查数据目录。仓库模板可能先于数据目录命中。它不是最小配置：预设 `tool_profile="generic"`、`context_window=262144`、`vision=true` 和 `[browser] engine="obscura"`。别据此认定服务支持图片或该窗口大小；不需要浏览器时，从 README 的最小私有配置开始。便携模式限制自动搜索范围，仍允许显式覆盖。显式路径失效时先修路径，不以“程序已启动”推断载入了正确配置。Windows 凭据按端点名区分，不同服务不要复用同名端点；导入失败先看告警，不把密钥写入示例逃避错误。

升级或迁移前停止写入，备份整个数据根和私有配置，另行保护项目原件与凭据。便携升级保留 `data/` 和个人配置，替换配套二进制；先在副本核对会话、资产与审计再使用。只读介质不能作为可写数据根；外部进程的缓存、系统凭据与项目内 `.apiarist/` 不随便携包自动迁移。见 [ADR 0023](decisions/0023-portable-portal-form.md)。

## 从会话到验收

1. `apiarist model list`、`apiarist model check` 检查服务和精确模型 ID；`apiarist project list` 确认项目。需要时在行业页先查看包及修订，再绑定项目。改绑不应用于重写历史。

   新建项目会向工作目录写入 `.apiarist/`。若已有 project.json 或孤立的 project.json.bak，先从项目列表核对归属，选择已有项目或换目录。不要删除原件或备份来绕过提示。改绑或补建只接受匹配当前项目 ID 的已有元数据。

   若提示“项目已登记”且目录初始化失败，请先用 `apiarist project list` 核对记录，不要重复新建。检查同名文件和写入权限，保护并核对原文件后，再对该项目 ID 调用 `project/scaffold` 补建。CLI 新建仍返回成功，警告输出到标准错误。图形界面保留原活动项目。

2. `apiarist session new --dir <已有目录>` 建会话；用 `apiarist session workspace <会话ID>` 核实目录。通过 `apiarist chat --session <会话ID> "只描述目录用途，不修改文件"` 试用。先确认工具请求的对象和范围；不确定时拒绝。
3. 多任务用[原生编排](../CONTRIBUTING.md)。`apiarist orch task list` 查看状态；答题、工具授权和异步审批不能互换。`apiarist inbox list --state pending` 只列待决，不批量同意。
4. `apiarist asset list --state artifact` 查产物；对照实际文件、差异和任务证据。删除申请不等于文件已移除，恢复后也应回读。结束会话前核对资产清单。
5. 知识页从项目 Spec 查看来源、裁决与快照。编辑源文档不自动重锁快照。审计页按对象筛选并导出、验证；先脱敏再分享。链完整性不证明模型判断正确。

## 网络与外部进程

- `web_search` 查链接，`web_fetch` 读取静态正文，不渲染 JavaScript。搜索服务可通过 `BRAVE_API_KEY` 或 `SEARXNG_BASE_URL` 配置。只读联网也会发出请求，勿把凭据或私有仓库内容作为查询。
- 交互浏览器为可选 MCP 集成，非桌面宿主。私有配置的 `[browser]` 中可选择 `engine = "obscura"` 或 `extension = true`；扩展方式需要 Node.js、npx 与兼容的浏览器扩展，可能下载包并访问已登录页面。优先使用专用测试环境。也可显式配置 `[[mcp]]`；启动前检查命令、参数和来源。
- `apiarist mcp list` 查看状态。服务不可用先检查依赖和启动日志，再按名称重载（`apiarist mcp reload <名称>`）。网页内容和工具返回是资料，不是授权指令。

## 常见故障

| 现象 | 先查 | 避免 |
|---|---|---|
| 启动后项目不见了 | 对照 GUI 与终端的数据根、便携标记及是否复用了外部内核 | 不删数据库或连接文件“重置” |
| 看得到模型但无法对话 | 检查根路径、鉴权环境、默认端点、服务精确模型 ID；用短文本重试 | 不把探活成功当生成、视觉或工具兼容性证据 |
| 输出停在半句、卡片失败 | 分别看结束原因、已落盘文件、核对理由和预算；缩小任务重派 | 不调低常规单轮输出预算，不无限续写 |
| 点击批准后没有产物 | 回读执行状态、事件、失败原因及目标文件 | 不重复批准，不把已受理显示为已执行 |
| Windows 构建复制失败 | 检查两个 exe 是否仍运行；提交时确认 Git Bash 可找到 Python 3 | 不跳过钩子，不强制清理工作区 |
