# 会话工作目录 / 工具循环 / 授权治理 · 端到端实机证据

> 公开版已将内网端点替换为 `model.invalid`；以下仅记录当时环境，不是现行配置。

日期：2026-11-10 · 状态：**全部通过** · 证据等级：本机实机（C）

## 方法

`scripts/verify-agent-tools.mjs`：Node 标准库起一个 OpenAI 兼容 mock 服务（按用户消息文本返回预设 tool_calls），
以独立 `APIARIST_DATA_DIR` 启动 `target/debug/apiarist.exe serve`，通过真实 loopback WS / JSON-RPC 跑完整链路；
脚本模拟用户裁定 `permission/reply` 并统计请求次数，断言全部基于可回读的落盘文件、状态库消息与模型请求内容。

- 临时数据目录：`D:\codes\apiarist\tmp\verify-agent-2026-11-10T07-29-11-478Z`
- mock 模型服务：`http://127.0.0.1:54389/v1`
- 内核可执行文件：`D:\codes\apiarist\target\debug\apiarist.exe`
- 断言：29 / 29 通过

## 断言结果

| # | 断言 | 结果 | 观察 |
|---|---|---|---|
| 1 | 新建会话自动分配独立工作目录 | PASS | D:\codes\apiarist\tmp\verify-agent-2026-11-10T07-29-11-478Z\data\workspaces\537b5113-6672-4166-bb65-c9ab71d245ff |
| 2 | 工作目录内 write_file 免授权 | PASS | 授权请求 0 次 |
| 3 | 工作目录内写入实际落盘 | PASS |  |
| 4 | assistant toolCalls 与 tool 结果都落库 | PASS | id=call_1 |
| 5 | 工具结果回灌下一轮模型上下文（配对完整） | PASS |  |
| 6 | 工具循环产生多个回合 | PASS | toolRounds=1 |
| 7 | 目录外 read_file 触发授权且 kind=fs | PASS | 授权请求 1 次 |
| 8 | 批准后能读到目录外内容 | PASS | OUT_A （共 1 行） |
| 9 | 同目录前缀内的后续访问免问（分级记忆） | PASS | 授权请求 0 次 |
| 10 | run_script 触发授权且 kind=exec | PASS | 授权请求 1 次 |
| 11 | PowerShell 脚本实际执行并返回输出 | PASS | 退出码：0 --- stdout --- PS_OK --- stderr ---  |
| 12 | allow_once 不会记住脚本执行类别 | PASS | 授权请求 1 次 |
| 13 | 用户拒绝后工具给出拒绝说明、脚本未执行 | PASS | 用户拒绝了此操作（执行脚本）。请改用会话工作目录内的方式完成任务，或向用户说明为何需要该权限。 |
| 14 | get_env 触发授权且 kind=env | PASS | 授权请求 1 次 |
| 15 | 拒绝读取时不泄漏变量值 | PASS | 用户拒绝了此操作（读取环境变量）。请改用会话工作目录内的方式完成任务，或向用户说明为何需要该权限。 |
| 16 | 允许后能读到环境变量值 | PASS | APIARIST_VERIFY_SECRET=S3CR3T-VERIFY |
| 17 | list_env 只给名称且免授权 | PASS | 授权请求 0 次 |
| 18 | 写其他会话目录不弹授权、直接硬拒绝 | PASS | 授权请求 0 次 |
| 19 | 其他会话目录没有被写入 | PASS |  |
| 20 | 两个会话目录互不相同 | PASS | D:\codes\apiarist\tmp\verify-agent-2026-11-10T07-29-11-478Z\data\workspaces\c88ce96f-5be9-4ee3-b72d-be863cb7595f |
| 21 | 可改绑到已存在的绝对目录 | PASS | D:\codes\apiarist\tmp\verify-agent-2026-11-10T07-29-11-478Z\bound |
| 22 | 改绑到其他会话目录被拒绝 | PASS | 工作目录与会话 c88ce96f-5be9-4ee3-b72d-be863cb7595f 的目录重叠（ADR 0004 D2 硬边界）：D:\codes\apiarist\tmp\verify-agent-2026-11-10T07-29-11-478Z\data\workspaces\c88ce96f-5be9-4ee3-b72d-be863cb7595f |
| 23 | 改绑到内核数据目录被拒绝 | PASS | 工作目录与会话 c88ce96f-5be9-4ee3-b72d-be863cb7595f 的目录重叠（ADR 0004 D2 硬边界）：D:\codes\apiarist\tmp\verify-agent-2026-11-10T07-29-11-478Z\data |
| 24 | 改绑到数据目录下的非会话目录被拒绝 | PASS | 禁止把内核数据目录（或其上级）绑定为会话工作目录：D:\codes\apiarist\tmp\verify-agent-2026-11-10T07-29-11-478Z\data\logs |
| 25 | 改绑后相对路径写入落在新工作目录 | PASS |  |
| 26 | 新建会话可指定工作目录 | PASS | D:\codes\apiarist\tmp\verify-agent-2026-11-10T07-29-11-478Z\specified |
| 27 | /workspace 可查询当前绑定目录 | PASS | 本会话工作目录：D:\codes\apiarist\tmp\verify-agent-2026-11-10T07-29-11-478Z\bound |
| 28 | CLI 终端显示授权提示并回传裁定 | PASS | exit=0 |
| 29 | CLI 授权后能看到脚本执行结果 | PASS | derr ---  工具处理完毕 [会话 537b5113-6672-4166-bb65-c9ab71d245ff \| 结束原因 end_turn \| 字数 6 \| 工具回合 1 \| 工作目录 D:\codes\apiarist\tmp\verify-agent-2026-11-10T07-29-11-478Z\bound]  |

## 内核启动日志（摘）

```
已读取配置文件: D:\codes\apiarist\apiarist.toml
端点 main：模型清单已从 /models 拉取（1 个）
端点 main 已加载: http://model.invalid/v1（默认=true）
apiarist-core 已启动： ws://127.0.0.1:54393/ws
状态库： D:\codes\apiarist\tmp\verify-agent-2026-11-10T07-29-11-478Z\data\apiarist.db
按 Ctrl-C 退出
端点 mock 工具调用档位：generic（标准 OpenAI 兼容）

```

## 边界说明

- 本验证使用 **mock 模型服务**返回预设 `tool_calls`；真实模型服务的 function calling 兼容性
  （`tools` / `tool_choice` / 流式分片 / `tool_call_id`）未实测，不得据此宣称已在内网真实模型上跑通。
- 本验证用的是**进程内约定级**门控（路径解析 + 授权 broker），不是 OS 级沙箱；
  `run_script` 获批后由 PowerShell 执行，可触达工作目录之外，这是已明示的残余风险（ADR 0004 第 5 节仍 `OPEN`）。
- GUI 授权面板**未做像素级人工取证**（代码已编译通过、协议层已验证）；CLI 终端确认已由断言覆盖（文本输出级，非人工交互取证）。
