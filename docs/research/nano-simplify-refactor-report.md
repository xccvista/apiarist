# apiarist × nano-skill / nanolize 精简重构报告

- 日期：2026-12-24
- 基线提交：`2dde013`（`2dde013fba67a8e1939c1d07703e5ad1fe8614c1`）
- 重构提交：`68fa206`
- 工作分支 / worktree：`agent/nano-simplify` / `.worktrees/nano-simplify`（主线工作区未触碰）
- 工具版本：nanolize `v1.1`；tokenizer = `tiktoken 0.12.0 / cl100k_base`

## 1. 摘要

按 NVIDIA 开源项目 `NVlabs/nanolize` 官方文档完成两件事：

1. 在当前环境（Windows 本地 + Linux 云主机）安装 `nanolize` CLI 与 `nano-skill`（`nano-coding`、`nano-code2video`），并跑通官方 capability demo。
2. 在独立分支 `agent/nano-simplify` 对 apiarist 做**低风险结构精简**：抽取重复样板（RPC 参数取值、dispatch 展开、重复 helper、视图小部件），不改 RPC 方法名、JSON 字段、UI 行为与公开 API。

实测结果（全部为工具输出，无估算）：

| 指标 | 基线（`2dde013`） | 重构后 | 变化 |
|---|---:|---:|---:|
| `crates` 静态 token（nanolize `count-tokens`，source） | 1,451,388 | 1,448,043 | **−3,345** |
| `crates` 静态 token（source + configuration） | 1,487,053 | 1,483,708 | **−3,345（−0.22%）** |
| 全仓已计数 token（代码快照，不含本报告文件） | 7,670,301 | 7,667,033 | **−3,268（−0.04%）** |
| `crates/**/*.rs` 行数（逐文件逐行计数） | 146,220（994 文件） | 145,948（995 文件） | **−272 行**（新增 1 个 22 行模块） |
| `nanolize inspect` source lines | 122,464 | 122,192 | **−272** |
| 自动化测试 | 1555 passed / 0 failed / 4 ignored | 1555 passed / 0 failed / 4 ignored | 持平，全绿 |

> 全仓口径说明：代码快照排除了本次新写的报告文档本身（4,278 tokens）以便与基线同口径比较；包含本报告的完整工作树 `count-tokens` 结果为 7,671,311 tokens。配置 token 比基线 +77，来自 `.githooks/pre-commit` 的 worktree 环境修复（见 §4）。

## 2. nanolize 学习与安装

### 2.1 官方机制要点

阅读材料：仓库 `README.md`、`docs/manual.zh-CN.md`、`docs/other-languages.md`（Rust 部分）、`AGENTS.md`、`CONTRIBUTING.md`、`nano-skill/README.md`、`nano-skill/nano-coding/SKILL.md`、`src/skills/simplify-code/SKILL.md`、`src/nanolize/code_size.py` 及验证脚本头部。

- 工作流：discover / inspect → 写出 capabilities 计划 → 冻结原行为基线（baseline）→ 独立重写/简化 → 验证与有界修复 → 输出报告。
- `count-tokens`：使用固定 tokenizer（`cl100k_base`）统计源码与配置文本 token；**不是**线上模型 API 计费 token。
- `inspect`：静态复杂度/候选清单（精确重复函数体等），官方文档明确它只是候选，不等于可安全删除或语义等价。
- 验证设施：baseline guard、differential testing、leaf knockout、code quality 检查；缺少 bwrap 等强隔离时按官方说明退化到静态工具与本地验证。
- 核心原则：不删除有文档契约的公开 API、不引入行为变化、每次改动必须有可验证基线。

### 2.2 安装与验证

- Linux 云主机（可访问 GitHub）：`uv tool install --python 3.12 git+https://github.com/NVlabs/nanolize.git` → `~/.local/bin/nanolize`，`nanolize --version` = `v1.1`。
- Windows 本地（GitHub 直连被重置，PyPI / rust-lang 可访问）：在云主机 `uv build --wheel` 构建 `nanolize-1.1-py3-none-any.whl`，上传后本地 `uv tool install --force --python 3.12 <wheel>` → `C:\Users\dev\.local\bin\nanolize.exe`，`nanolize --version` = `v1.1`。
- `nano-skill`：`nano-coding`、`nano-code2video` 安装到 Windows 三个 skill 目录
  （`...\agent_mode\workspace\.skills`、`C:\Users\dev\Doubao\skills`、`C:\Users\dev\.agents\skills`）
  以及 Linux 云主机 `/home/user/.doubao/agent_mode/workspace/.skills`。
- 行为验证：在云主机用工具自带 venv 的 Python 运行官方 demo `docs/examples/run_capability_demo.py`，跑通 capability 选择、budget met、retained_feature_regression 验证流程。
- 未运行项：`simplify-code` 的 live review job 需要配置模型 runner / Codex / Claude 及授权，本机未配置，因此未执行；本次采用其静态工具（`count-tokens`、`inspect`）+ 冻结基线 + 本地完整自动化测试替代，且未伪造 live review 结果。

## 3. 基线（重构前）

- 采样对象：worktree `.worktrees/nano-simplify` 在 `2dde013` 的干净状态。
- 测试命令：清除用户环境变量 `APIARIST_CONFIG` 后 `cargo test --workspace`。
  - 说明：ambient 环境（保留 `APIARIST_CONFIG=C:\Users\dev\AppData\Local\apiarist\apiarist.toml`）下，既有用例 `apiarist-core config::tests::config_candidates_ends_with_data_dir_and_has_no_duplicates` 失败（left 14 / right 15）；未改动的 `2dde013` 同样失败，属于环境相关既有失败，非本次改动引入。清除该变量后基线全绿。
  - 基线：**19 个 test target，1555 passed / 0 failed / 4 ignored**（实测日志）。
- 测试覆盖（用例级）：`crates` 下约 317 个测试文件、约 1437 个 `#[test]` / `#[tokio::test]` 属性；`ignored` 4 条。
- 行覆盖率：未测量。`cargo-llvm-cov` 未安装，`rustup component list --installed` 无 `llvm-tools-preview`，且全量插桩需要重编译整仓并重跑约 9 分钟测试；报告不给出任何虚构覆盖率百分比。
- `nanolize count-tokens`（全仓）：7,670,301（source 1,588,964 + configuration 6,081,337），1,477 个已计数文件，`complete=false`（87 个二进制/图片文件无法按文本解码，列入 warnings），`left_out=[".git"]`。
- `nanolize count-tokens`（`crates`）：1,487,053（source 1,451,388 + configuration 35,665），1,027 个文件，`complete=true`。
- `nanolize inspect`：802 source files / 122,464 source lines / 171 functions / 942 branches / 45 candidates（`candidates_truncated=true`）。

## 4. 重构内容（分支 `agent/nano-simplify`）

原则：只做行为等价的样板收敛与重复 helper 合并；不删公共 API、不删被文档/测试使用的代码、不改协议与界面行为。`git diff --stat`：44 个已跟踪文件，+432 / −542 行；其中 Rust 已跟踪文件 41 个 +247/−541、新增 `crates/apiarist-view/src/ui/app/inspector_widgets.rs`（22 行）、新增本报告（160 行），另含 `.githooks/pre-commit` 的 3+/1− 环境修复。

| 类别 | 改动 | 关键文件 |
|---|---|---|
| 提交门禁环境修复（连带） | linked worktree 下 Git 会向 hook 注入绝对路径 `GIT_DIR` / `GIT_INDEX_FILE`，测试在临时目录创建 git 仓库时会误用当前 worktree index（首次 `git commit` 触发 36 个既有用例报 `index.lock` 冲突）。在 `run_gate` 中为门禁子进程 `env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE -u GIT_PREFIX`，不跳过任何门禁 | `.githooks/pre-commit` |
| dispatch 展开样板 | 33 处 `let f = X; if f != UNHANDLED { return f; }` 收敛为 `try_domain!(...)` 宏（宏 9 行），`Option` 返回的知识读取分支保持原样 | `crates/apiarist-core/src/endpoint/dispatch/mod.rs`（218 → 150 行，按仓库行数口径） |
| chain 适配层样板 | 删除 `chain/session_progress` 内 45 行 `ProjectId<'a>` + 4 个 `From` impl + 两层 `SessionProgressFrame` trait 纯样板，直接调用既有 `crate::chain::session_progress(&app.store, project_id, session_id)`；错误文本仍为 `format!("{e:?}")`，与原 `Debug` 输出等价 | `crates/apiarist-core/src/endpoint/dispatch/chain.rs` |
| RPC 参数取值 | 新增 `param_str(params, key)`，替换 endpoint dispatch 子树 23 个文件中 125 处重复 `params.get("x").and_then(|v| v.as_str()).unwrap_or("")` | `endpoint/frames.rs` + 23 个 `endpoint/dispatch/*.rs` |
| 重复 helper 统一 | `rel_posix`（glob/grep → `tools/search/mod.rs`）；`sha256_hex` → `audit::record::sha256_hex`；`is_slug` / `valid_slug` → `capability::is_slug`；`opt_str` → `orchestrator::task_spec::opt_str`；`status_zh` → `orchestrator::notify::status_zh` | `tools/search/*`、`state/backup_maintenance.rs`、`tools/fs/archive.rs`、`state/row_mappers_schema.rs`、`industry/scan.rs`、`orchestrator/*`、`endpoint/wake.rs` |
| 视图小部件 | 检查器三页重复的 `section_title` / `section` / `empty` 合并到共享模块 `inspector_widgets`；`dot` 复用 `helpers_view::dot_color` | `ui/app/inspector_widgets.rs`（新）、`inspector_{assembly,assets,caps}_page.rs`、`shell/project.rs`、`ui/helpers_view.rs` |

## 5. 重构后验证结果（全部实测）

| 检查项 | 命令 | 结果 |
|---|---|---|
| 编译 | `cargo check --workspace --all-targets` | exit 0 |
| 格式 | `cargo fmt --all -- --check` | exit 0 |
| Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0，零警告 |
| 单文件行数门禁 | `bash scripts/check_rs_lines.sh` | PASS：所有 `crates/**/*.rs` < 300 行 |
| 生产 panic 门禁 | `python scripts/unwrap_scan.py --gate` | PASS：生产代码零 panic 点 |
| 全量测试 | `cargo test --workspace`（清除 `APIARIST_CONFIG`） | **exit 0：19 targets，1555 passed / 0 failed / 4 ignored**，日志记录耗时 531.9s |
| 行为等价 | 同基线对比测试结果 | 通过/失败/忽略数与基线完全一致（1555 / 0 / 4） |

## 6. 优化前后对比（同一测量口径）

### 6.1 nanolize 静态 token

| 范围 | 项 | 优化前 | 优化后 | 变化 |
|---|---|---:|---:|---:|
| 全仓 | total | 7,670,301 | 7,667,033 | −3,268（−0.04%） |
| 全仓 | source | 1,588,964 | 1,585,619 | −3,345 |
| 全仓 | configuration | 6,081,337 | 6,081,414 | +77（hook 环境修复） |
| 全仓 | 已计数文件 / unmeasured | 1,477 / 87 | 1,478 / 87 | +1 文件（新模块） |
| `crates` | total | 1,487,053 | 1,483,708 | **−3,345（−0.22%）** |
| `crates` | source | 1,451,388 | 1,448,043 | −3,345 |
| `crates` | configuration | 35,665 | 35,665 | 0 |
| `crates` | 已计数文件 | 1,027 | 1,028 | +1 |

> 全仓与 `crates` 的统计均不含本报告文件自身（报告 4,278 tokens，计入 configuration）；`.githooks/pre-commit` 从 1,091 → 1,168 tokens 计入 configuration。
> `complete=false` 原因不变：全仓中 87 个二进制/图片文件无法按文本解码（列入 warnings），两次采样一致；`crates` 子树两次均 `complete=true`。

### 6.2 代码体积与静态复杂度

| 指标 | 优化前 | 优化后 | 变化 |
|---|---:|---:|---:|
| `crates/**/*.rs` 文件数 | 994 | 995 | +1（`inspector_widgets.rs`） |
| `crates/**/*.rs` 行数（逐行计数） | 146,220 | 145,948 | **−272** |
| `nanolize inspect` source files | 802 | 803 | +1 |
| `nanolize inspect` source lines | 122,464 | 122,192 | −272 |
| `nanolize inspect` function_count | 171 | 171 | 0 |
| `nanolize inspect` branch_count | 942 | 942 | 0 |
| `nanolize inspect` candidates | 45（截断显示 20） | 45（截断显示 20） | 0 |

### 6.3 测试结果

| 项 | 优化前 | 优化后 |
|---|---:|---:|
| test targets | 19 | 19 |
| passed | 1555 | 1555 |
| failed | 0 | 0 |
| ignored | 4 | 4 |
| 结果 | 全绿 | 全绿 |

### 6.4 Token 消耗说明

- 本报告中的“Token”是 nanolize `count-tokens` 对源码/配置文本的**静态 tokenizer 计量**（`cl100k_base`），可重复、可复核；**没有**调用线上大模型，因此不包含也不虚构任何 API 计费 token 或推理 token。
- 全仓 token 中 configuration 在基线已占 6,081,337（文档、技能、配置等）；本次源码改动使 source 减少 3,345，同时 `.githooks/pre-commit` 环境修复增加 77 configuration tokens；若不计报告文档与 hook 修复，代码 source 的净减少量即 3,345。包含本报告的完整工作树为 7,671,311 tokens。

## 7. 限制与未验证项

1. 行覆盖率未测量（原因见 §3），不提供覆盖率百分比；测试覆盖以用例数量、测试目标数与行为回归结果作为基线证据。
2. nanolize live review job 未执行（无 runner 授权配置）；静态 `count-tokens` / `inspect` 与官方 demo 已实测通过。
3. 精简范围为保守的结构级去重，没有删除潜在死代码、没有改动公开 API / RPC 方法名 / JSON 字段 / UI 行为；因此总 token 降幅为 0.22%（`crates` 子树），不是大比例重写。
4. 全仓 `count-tokens` 为 `complete=false`（87 个图片/二进制文件不参与文本 token 计数），但前后使用同一文件集与同一 tokenizer，差异可比较。
5. 主线工作区 `D:\codes\apiarist` 原有未提交改动（包括 `docs/integration/*` 等）全程未触碰；本次所有改动只存在于 `.worktrees/nano-simplify` 的 `agent/nano-simplify` 分支。

## 8. 复现命令

```bash
# 进入重构 worktree
cd D:/codes/apiarist/.worktrees/nano-simplify

# 静态 token 与复杂度
nanolize count-tokens --json .
nanolize count-tokens --json ./crates
nanolize inspect --json .

# 门禁
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
bash scripts/check_rs_lines.sh
python scripts/unwrap_scan.py --gate

# 全量测试（PowerShell 需先移除 APIARIST_CONFIG）
Remove-Item Env:APIARIST_CONFIG
cargo test --workspace
```