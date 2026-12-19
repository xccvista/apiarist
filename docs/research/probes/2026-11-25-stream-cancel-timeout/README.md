# 流式中断与超时验证

> 公开版已将内网端点替换为 `model.invalid`；以下仅记录当时环境，不是现行配置。

日期：2026-11-25 · 环境：Ubuntu 26.04，`apiarist serve` + `apiarist chat` · 关联：[R2](../../open-items/R2-linux-runtime-port.md) · [端点联调](../2026-11-25-endpoint-integration/README.md)

## 场景与方法

| # | 场景 | 触发方式 |
|---|---|---|
| S-1 | 用户停止（流式中途） | 真实端点 `model.invalid` 流式输出期间执行 `apiarist session cancel` |
| S-2 | 上游提前断流（无 `[DONE]`） | 本地 stub 发送 2 个 SSE chunk 后直接断开连接 |
| S-3 | 上游 5xx | stub 返回 500 JSON |
| S-4 | 上游流停滞（超时） | stub 发送 1 个 chunk 后 sleep，客户端 120s 总超时 |
| S-5 | 无活跃轮时 cancel | 对已结束会话再次 `session cancel` |

stub 见 `stub.py`（历史文件，未随附），端点配置见 `apiarist.toml`（历史文件，未随附）（`tool_profile = generic`，数据目录 `/tmp/r2-stub/data`）。

## 结果

| # | 实测 | 判定 |
|---|---|---|
| S-1 | `session cancel` 返回「已请求停止（活跃轮：true）」；CLI 输出 `结束原因 cancelled`、`字数 176`；库内 assistant 行保留 176 字符正文 + 48 字符 reasoning | 通过 |
| S-2 | 修复前输出 `部分` 后按 `end_turn` 收尾（字数 2）→ **风险**；修复后：`Error: 模型调用中断：上游流未正常结束（缺少 [DONE] 与 finish_reason），本轮内容可能被截断`，退出码 1，2 字符仍保留 | **已修复** |
| S-3 | CLI 输出 `Error: 上游错误（500）：{...}`，退出码 1；库内只有 user 行（无 assistant 行） | 通过 |
| S-4 | 修复后恰好 120s 中断：`Error: 模型调用中断：上游超时（120s 未完成响应）：error decoding response body`，退出码 1；已收 4 字符仍落库；内核随后健康 | **已修复**（文案区分超时） |
| S-5 | 「已请求停止（活跃轮：false）」，退出码 0 | 通过（幂等） |

S-1 结束后用新会话发起短对话正常返回，内核未因取消受影响。

## 发现与修复（2026-11-25）

1. **无 `[DONE]` 的提前断流曾被记为 `end_turn`**：用户与客户端无法区分「模型写完」与「连接被掐断」。
   - 修复：`provider.rs` 流循环记录终止标记（`data: [DONE]` 或任一帧 `finish_reason`）；两者都缺失时发错并中止，不再发 `Delta::Done`。部分文本仍保留。
   - 验证：stub 断开场景由 `end_turn` 变为明确报错（`reset-after-fix.log`）；真实端点普通对话仍为 `end_turn`。
2. **超时错误文案不区分原因**：120s 总超时曾表现为 `响应流中断`。
   - 修复：连接/读流阶段分别判断 `reqwest::Error::is_timeout()`，映射为「上游超时（120s…）」；超时时长提取为常量 `UPSTREAM_TIMEOUT_SECS`。
   - 验证：`stall-after-fix.log` 明确标注超时。
3. **无按 chunk 的空闲超时**：当前仍只有 120s 总超时；长回答（>120s）会被整轮中止。未改，留作后续（需改成「首包超时 + 空闲超时」）。

单测：`is_done_marker`（含空块/注释行反例）与 `finish_reason` 解析，`cargo test -p apiarist-core --lib` 19 项通过。

## 文件

| 文件 | 说明 |
|---|---|
| `cancel2.log` | S-1：真实端点流式输出 176 字后取消 |
| `reset.log` | S-2：断流 |
| `error.log` | S-3：500 |
| `stall.log` | S-4：停滞 120s 超时（含耗时） |
| `serve-real.log` / `serve-stub.log` | 两次内核启动日志 |
| `reset-after-fix.log` / `stall-after-fix.log` | 修复后重测（断流报错、超时文案） |
| `stub.py` / `apiarist.toml` | 复现用 stub 与端点配置 |

## 复现

```bash
# S-1
APIARIST_DATA_DIR=/tmp/r2-stream/data ./target/debug/apiarist serve &
SID=$(APIARIST_DATA_DIR=/tmp/r2-stream/data ./target/debug/apiarist session new | head -1)
APIARIST_DATA_DIR=/tmp/r2-stream/data ./target/debug/apiarist chat --session "$SID" '请从 1 数到 800，只输出数字。' &
sleep 4; APIARIST_DATA_DIR=/tmp/r2-stream/data ./target/debug/apiarist session cancel "$SID"

# S-2/S-3/S-4：先起 stub，再按 /tmp/r2-stub/mode 切换 reset | error | stall
python3 stub.py &
APIARIST_DATA_DIR=/tmp/r2-stub/data APIARIST_CONFIG=/tmp/r2-stub/apiarist.toml ./target/debug/apiarist serve &
```
