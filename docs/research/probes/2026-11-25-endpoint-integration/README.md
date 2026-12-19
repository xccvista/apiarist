# 模型端点联调（R2 §5-2）

> 公开版已将内网端点替换为 `model.invalid`；以下仅记录当时环境，不是现行配置。

日期：2026-11-25 · 环境：Ubuntu 26.04 / 内核 `apiarist serve` + CLI `apiarist chat` · 数据目录 `/tmp/r2-integration/data`（已清理） · 关联：[R2](../../open-items/R2-linux-runtime-port.md) · [ADR 0008](../../../decisions/0008-tool-call-profile-strata.md)

## 端点

- `http://model.invalid/v1`（当时私有配置中的 `main`，默认端点）。
- 模型：`radiance`（由 `/v1/models` 自动拉取）。
- 工具调用档位：启动日志 `端点 main 工具调用档位：qwen3_strata（自动探测）`。

## 断言与结果

| # | 断言 | 实测 | 判定 |
|---|---|---|---|
| E-1 | 基础对话 | 「1+1 等于 2。」`stopReason=end_turn`，0 工具回合 | 通过 |
| E-2 | 工具循环 | 单轮并行调用 `list_dir` + `write_file`，`toolRounds=1`，文件 13 字节 | 通过 |
| E-3 | 覆盖保护 | 覆盖为「第二版：覆盖测试」时提示旧内容入回收区并打印 `sha256 旧 388c600afd54 → 新 0f33b359b47a`；回收文件 13 字节且内容为旧版 | 通过 |
| E-4 | `run_script` | 授权面板显示「执行脚本（bash）」与完整命令；允许一次后 `echo hello-from-bash && pwd` 退出码 0，cwd 为会话工作目录 | 通过 |
| E-5 | 状态库 | `schema_version=4`；`permission_grants` / `write_intents` / `trash_items` / `audit_events` / `schema_migrations` 均已建；`messages` 的 assistant 行含 `tool_json` 与 `reasoning` | 通过 |

补充：联调前 `target/debug/apiarist` 是旧构建（不含回收区/治理表），重新 `cargo build -p apiarist-cli` 后才通过 E-3/E-5；内核 SIGTERM 后 `endpoint.json` 正常清理，无残留进程。

## 复现

```bash
rm -rf /tmp/r2-integration && mkdir -p /tmp/r2-integration/data
APIARIST_DATA_DIR=/tmp/r2-integration/data ./target/debug/apiarist serve &
APIARIST_DATA_DIR=/tmp/r2-integration/data ./target/debug/apiarist chat '用 write_file 在工作目录创建 hello.txt，内容为「你好，apiarist」。'
# 取上一步输出的会话 id，覆盖写：
APIARIST_DATA_DIR=/tmp/r2-integration/data ./target/debug/apiarist chat --session <id> '用 write_file 把 hello.txt 覆盖为「第二版：覆盖测试」。'
# 授权确认读 stdin：1 = 允许一次
printf '1\n' | APIARIST_DATA_DIR=/tmp/r2-integration/data ./target/debug/apiarist chat --session <id> '用 run_script 执行 echo hello-from-bash && pwd。'
```

## 文件

| 文件 | 说明 |
|---|---|
| `chat1.log` | 建文件（`list_dir`/`write_file` 工具流程可选） |
| `chat2.log` | 覆盖写与回收区提示 |
| `chat3.log` | `run_script` 授权与 bash 执行 |
| `serve.log` | 端点加载、档位探测、ws 地址 |

## 未覆盖

- 流式中断 / 超时、多轮串行工具、MCP 外部 server：中断与超时已另做验证，见 [流式中断与超时](../2026-11-25-stream-cancel-timeout/README.md)；后两项未覆盖。
