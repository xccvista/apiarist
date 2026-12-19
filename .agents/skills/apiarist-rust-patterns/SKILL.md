---
name: apiarist-rust-patterns
description: apiarist 仓 Rust 设计模式选型、模块重构与大文件拆分、反模式与安全红线防线。当要设计模块结构、选设计模式、拆大文件、重构代码、review Rust 实现方案时使用。红线与门禁仍以 AGENTS.md 和 rust-best-practices 为准，本 skill 不替代它们。
---

# apiarist Rust 设计模式与重构

本 skill 沉淀自三份外部资料并结合本仓惯例做了裁剪：

- [Rust Design Patterns（rust-unofficial 书）](https://rust-unofficial.github.io/patterns/) — 模式目录与深层展开
- rust-idioms skill（awesome-agv）— 安全不变量与反模式清单
- ECC rust-patterns skill — 中文惯用法速查

**与既有规范的关系（冲突时一律以它们为准）：**

| 规范 | 管什么 |
|---|---|
| 仓根 `AGENTS.md` | 红线、门禁五条、本仓惯例（最高优先） |
| [rust-best-practices](../rust-best-practices/SKILL.md) | 错误处理/结构/性能/测试基础规范与自查表 |
| **本 skill** | 设计模式选型、重构拆分方法论、反模式防线 |

**AGENTS.md §2 三处覆盖，抄外部资料时必须避开：**

1. 错误处理统一 `anyhow::Result`，**`thiserror` 依赖已删除，不要加回来**（外部资料普遍建议「库用 thiserror」，本仓不适用）。
2. 保留 8 处平台 FFI `unsafe`（全部带 `// SAFETY:`），新增 unsafe 必须向用户单独说明。
3. 日志走 core 自带 stderr logger（`apiarist_core::logging`），不引入 env_logger/tracing。

## 何时用 / 何时不用

| 场景 | 用不用 |
|---|---|
| 设计新模块结构、决定抽象层次 | **用**（patterns.md） |
| 在几个设计模式之间做选型 | **用**（patterns.md） |
| 文件逼近 300 行红线要拆、重构旧模块 | **用**（refactoring.md） |
| review 别人/模型生成的 Rust 代码 | **用**（anti-patterns.md 过防线） |
| 写第一行业务代码、修 lint、跑门禁 | 不用，走 `rust-best-practices` |
| 纯文档 / 纯调研 | 不用 |

## 工作流

### 第 1 步：模式选型 → `references/patterns.md`

先问 YAGNI：Rust 类型系统已经消灭了大量 GoF 模式（Strategy 就是 trait，不需要单独模式）。
需要引入模式时按 patterns.md 的选型表对号入座，**apiarist 已落地的模式优先复用**（`*Input` 结构体、
`sync_ext` 锁恢复、newtype ID、typestate 状态机），不要重新发明。

### 第 2 步：重构拆分 → `references/refactoring.md`

铁律三条：**按职责拆不按大小拆**、**纯搬移不改逻辑**、**回滚目标是跑前快照而不是 HEAD**
（本仓常年脏，`git checkout --` 会抹掉未提交成果）。拆完跑 AGENTS.md 门禁五条。

### 第 3 步：review 防线 → `references/anti-patterns.md`

先跑机器校验（覆盖 anti-patterns.md 的可机械判定子集）：

```bash
python3 .agents/skills/apiarist-rust-patterns/scripts/pattern_scan.py          # 扫描报告
python3 .agents/skills/apiarist-rust-patterns/scripts/pattern_scan.py --gate   # ERROR 未清零即退出 1
```

再人工过一遍反模式清单。最易踩的三条：

- `let _ = mutex.lock()` —— guard 当场被 drop，临界区裸奔（本仓用 `sync_ext` 就是为了这个）
- 生产代码 `unwrap()` / `expect()` / 静默 `let _ =` 吞 Result
- 新代码直接写 `rgb(常量)`（必须先入语义 token 表）

### 第 4 步：门禁

模式选型与重构不豁免门禁。交付前照旧：

```bash
cargo test --workspace                                  # 基线 670，只增不减
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
bash scripts/check_rs_lines.sh                          # 单文件 < 300 行
python3 scripts/unwrap_scan.py --gate                   # 生产 panic 点 = 0
python3 .agents/skills/apiarist-rust-patterns/scripts/pattern_scan.py --gate   # skill 层 ERROR 清零
```

## 校验与规范分工

**规范层级**（冲突时从上到下）：仓根 `AGENTS.md` → `rust-best-practices` skill →
本 skill references → 外部资料原文。本 skill 没有独立 spec 文档，格式规范以
skill-creator 的编写规则为准（frontmatter `name` 与目录名一致、description 含
what+when、正文 <500 行、长材料进 references）。

**机器校验**（`scripts/pattern_scan.py`，ERROR 阻断 / WARN 盘点）：

| 规则 | 内容 | 级别 |
|---|---|---|
| E1 | 杂物间命名（misc/helpers/utils.rs）、编号名（xxx_1.rs） | ERROR |
| E2 | sync_ext 之外手写锁毒化恢复 | ERROR |
| E3 | thiserror / tracing / env_logger 依赖回潮 | ERROR |
| E4 | transmute、Arc<RefCell>、deny(warnings)、assert!(true/false)、Box<dyn Error>、const Atomic | ERROR |
| E5 | AGENTS.md §2 登记清单（5 文件 8 处）之外新增 unsafe | ERROR |
| E6 | too_many_arguments 豁免缺「字段集不重合」论证注释 | ERROR |
| W1 | async fn 体内同步 I/O（启发式，CLI 一次性进程/收尾路径可豁免，需人工复核） | WARN |
| W2 | rgb 字面量色值（存量债盘点；新代码禁止） | WARN |
| W3 | `let _ =` 缺邻近静默原因注释（口径：前一行或行尾） | WARN |

**人工判断**（脚本判不了，review 时逐条过）：模式选型是否得当（patterns.md 选型表）、
拆分是否按职责、纯搬移校验（丢失 0/变化 0）、错误文案是否面向用户、
`let _ =` 的「对端已消失」语义是否成立、W1 命中的执行上下文是否真在 tokio runtime 上。

## apiarist 模式决策速查

| 你要解决的问题 | 本仓的既定做法 | 不要做 |
|---|---|---|
| 函数参数 ≥7 个 | 具名入参结构体 `*Input`（见 `state/types_inputs.rs`） | `#[allow(clippy::too_many_arguments)]` |
| 锁中毒恢复 | `sync_ext` 的 `lock_recover` / `read_recover` / `write_recover` | 业务代码手写 `unwrap_or_else(\|e\| e.into_inner())` |
| 取 SQLite 连接 | `Store::conn()` | `self.conn.lock().unwrap()` |
| 可容忍的次要失败 | `.ignore_with_log("中文短句")` | `let _ =` 静默吞掉 |
| 同构 ID 传参 | newtype 包装（防参数错位） | 裸 `u64` / `String` 混传 |
| 生命周期状态机 | 枚举 + 穷尽 match（必要时 typestate） | 字符串状态 + `_ =>` 通配 |
| 拆文件 | `X/mod.rs` + 职责文件 + `X/tests/` | `misc.rs` / `helpers.rs` / `utils.rs` / `xxx_1.rs` |
| 颜色 | 语义 token 表 | `rgb(常量)` |
| 错误处理 | `anyhow::Result` + 中文文案 | 重新引入 thiserror / 结构化错误枚举 |

## 资料溯源

外部资料仅取「模式知识 + 安全清单」，apiarist 特定决策一律以本仓代码与 AGENTS.md 为准。
引用时注明出处，不要把外部 skill 的 thiserror/tokio/tracing 建议直接搬进本仓。
