# R14：是否保留 Ratatui

日期：2026-11-25 · 状态：**已裁定：不保留**（[ADR 0015](../../decisions/0015-plugin-boundary-and-terminal.md)，U19） · 关联：[PLAN](PLAN.md) · [ADR 0005](../../decisions/0005-ui-framework-gpui-kit.md) · [ADR 0012](../../decisions/0012-ubuntu-26-platform-pivot.md)

## 1. 问题

是否保留 Ratatui（终端 UI）作为无 GUI 环境的应急入口。注意当前并没有 Ratatui 代码，问题实质是「是否要新建并长期维护一套 TUI」。

## 2. 现有事实（`FACT`）

| 项 | 现状 | 证据 |
|---|---|---|
| Ratatui / crossterm 依赖 | **零**；全仓 `Cargo.toml` 无 `ratatui` / `crossterm` / `tui` | 全仓 grep 无匹配 |
| CLI 能力 | `serve` / `session` / `chat` / `model` / `mcp` | [main.rs:134-138](/crates/apiarist-cli/src/main.rs#L134-L138) |
| `chat` 形态 | **一次性**：发一条 prompt、流式打印、退出；非交互式会话 | [main.rs:319-365](/crates/apiarist-cli/src/main.rs#L319-L365) |
| 授权交互 | CLI 收到 `permission/request` 时用终端问答回复 | [main.rs:348](/crates/apiarist-cli/src/main.rs#L348) |
| 目标环境 | 物理机 Ubuntu 26.04 + Wayland；GUI 为默认形态 | ADR 0012 |
| 视图状态 | 视图可关闭重连；内核常驻 / 绑定生命周期 | ADR 0007 |

## 3. 场景盘点

| 场景 | 是否真实存在 | 现有 CLI 是否够用 |
|---|---|---|
| SSH 远程到本机 | 可能，但产品定位是「本机个人工作台」 | `chat` 够用；无多会话浏览 |
| 无 Wayland / GUI 启动失败 | 可能（驱动、远程桌面） | `serve` + `chat` 够用 |
| CI / 脚本调用 | 存在 | `serve` + `chat` 够用（脚本化） |
| 低配设备 | 目标 8–16 GB，非无终端设备 | 不需要 TUI |
| 长时间多会话监控 | 存在，但属 GUI 场景 | TUI 才有意义 |

> 结论：真正需要「终端里的多面板」的只有「SSH + 长时间多会话」这一种，且与「单用户本机长期在线」定位弱相关。

## 4. 候选方案

| 方案 | 做法 | 成本 | 风险 |
|---|---|---|---|
| A 不保留（推荐） | 明确不做 TUI；无 GUI 时用 CLI + 日志 | 0 | SSH 场景体验差，但有 `chat` 兜底 |
| B 保留极简 TUI | 会话列表 + 消息 + 授权面板 | 中高：需持续跟随内核协议演进 | 与 GUI 功能重复；两套视图语义漂移 |
| C 增强 CLI 而非 TUI | 补 `session list/show`、`--follow`、非交互授权策略 | 低 | 仍无多面板，但覆盖脚本与 SSH |

## 5. 判据

1. 维护成本必须低于它替代的场景价值。
2. 不得出现「TUI 与 GUI 对同一状态解释不一致」。
3. 无 GUI 时用户仍能完成核心动线：发起会话、看到流式输出、处理授权、查看结果。

## 6. 建议

**A + C**：不保留 / 不新建 Ratatui；把投入放在 CLI 的可用性上。

- 补 `session list` / `session show <id>`（只读浏览历史）。
- `chat` 增加 `--session <id>` 续聊与 `--follow` 观察模式。
- 授权在非交互环境用显式策略参数（如 `--deny-by-default`），不做隐式放行。
- 文档明确：无 GUI 时是「脚本化 + 单轮对话」体验，不是完整工作台。

## 7. 待定 / 需裁定

- 是否接受「无 TUI」的定位（建议接受）。
- 若未来出现强 SSH 需求，再单独立项；不在本期预留抽象。
- CLI 增强是否进本期范围（建议进，成本低、直接服务 R2 冒烟）。

## 8. 裁定结果（2026-11-25）

用户采纳第 6 节建议，写入 [ADR 0015](../../decisions/0015-plugin-boundary-and-terminal.md) D8：**不保留、不新建 Ratatui**；改为增强 CLI（`session list` / `session show`、`chat --session`、非交互授权策略）。CLI 增强的排期随 R2 实现一并安排。
