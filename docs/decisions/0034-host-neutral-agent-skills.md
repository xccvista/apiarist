# ADR 0034 · 跨宿主 Agent Skill 目录：`.agents/skills/` 单一真相源 + 宿主适配层

日期：2026-12-19 · 状态：`USER 询问后落地`（用户指出 `.trae` / `.workbuddy` / `.claude` / `.codex` 是外部 Agent 的专有默认目录，要求通用化处理）
关联：[ADR 0033](0033-local-model-delegation-routing-and-single-flight.md)（本地模型委派 skill 的内容与机制）、
[治理登记说明](../research/automated-capability-intake.md)（Skill 结构抽样与宿主边界）

## 1. 背景

此前仓内 12 个开发/委派 skill 都放在 `.trae/skills/`。`.trae`、`.claude`、`.codex`、`.workbuddy`
都是某个外部 Agent 的专属默认目录，不是跨宿主约定：

- Agent Skills 开放规范只约定「一个目录包含 `SKILL.md`（frontmatter 至少 `name` + `description`）+
  可选 `scripts/` / `references/` / `assets/`」和渐进披露，**不规定唯一宿主目录**；各宿主各自扫描
  自己的默认目录或约定的跨工具目录。 [Agent Skills 规范](https://agentskills.io/specification)
- 跨工具约定目录是 `.agents/skills/`：Trae 文档明确其为 Agent Skills 规范约定的目录（启用开关后
  运行时自动发现，与 `.trae/skills/` 重名时优先 `.trae/skills/`）；VS Code 文档列 Codex 项目级为
  `.agents/skills/`、Claude Code 项目级为 `.claude/skills/`；GitLab 文档同样把 `.agents/skills/`
  作为跨工具标准目录。 [Trae 技能文档](https://docs.trae.cn/ide/skills)、
  [VS Code Agent Skills reference](https://code.visualstudio.com/docs/agents/reference/agent-skills-reference)、
  [GitLab Agent Skills](https://docs.gitlab.com/user/duo_agent_platform/customize/agent_skills/)
- Claude Code 官方仍以 `.claude/skills/` 为项目级技能目录。 [Claude Code skills 文档](https://code.claude.com/docs/en/skills)
- WorkBuddy 的项目级技能目录为本机与用户口径中的 `.workbuddy/skills/`（桌面端可能另有版本差异）。

因此把 skill 只放在 `.trae/skills/`，等于隐式绑定 Trae 宿主；skill 正文虽然是通用格式，其它宿主
不会自动扫描到。

## 2. 裁定

### D1 唯一真相源改为 `.agents/skills/`

- 将 `.trae/skills/*` 整体迁到 `.agents/skills/*`（12 个 skill，原相对深度不变：
  `.agents/skills/<name>/SKILL.md` 与 `.trae/skills/<name>/SKILL.md` 同为仓库根下两级，
  skill 内部 `../../../AGENTS.md` 等相对链接不需要改写）。
- 仓内现行脚本与文档统一指向 `.agents/skills/`：
  `scripts/gen_integration_manifest.py`（manifest 自动提取）、`scripts/run_card.py`、
  `AGENTS.md`、`CONTRIBUTING.md`、集成指南 §1/§2/§3/§6/§8、ADR 0033 及现行设计文档。
- 有日期的历史记录（如 `mcode-absorption-spec.md`、`refactor-tasks-for-local-model.md`、
  `automated-capability-intake.md`）保留当时的 `.trae/skills/` 原文，不改写历史快照。

### D2 宿主专属目录只做适配层，不复制第二份真相源

- 新增 `scripts/sync_agent_skills.py`：从 `.agents/skills/` 生成宿主需要的技能目录。
  - 默认 `--mode copy`：跨平台覆盖同名 skill 副本，保留目标目录中其它宿主自有 skill；
  - `--mode link`：优先符号链接，Windows 失败时退回目录联接（junction）；
  - `--host claude|workbuddy|trae|all`：映射到 `.claude/skills/`、`.workbuddy/skills/`、
    `.trae/skills/`；
  - `--host codex`：原生读取 `.agents/skills/`，无需适配（仅提示/自检）；
  - `--dest <目录>`：未来宿主或版本差异的通用扩展入口；
  - `--check`：检查已生成适配是否与真相源漂移。
- `.claude/skills/`、`.trae/skills/`、`.workbuddy/` 均列入 `.gitignore`；适配目录是本地缓存，
  不提交重复副本，也不要直接改适配目录（改真相源后重跑同步）。
- 不使用「必须提交符号链接」方案：Windows 无开发者模式或 clone 未保留 symlink 时会退化为普通
  文本文件，反而破坏发现；目录联接同样不跨平台可提交。

### D3 发现路径保持两条，互不替代

- **宿主原生发现**：Codex 直接读 `.agents/skills/`；Trae 需在设置中启用 `.agents` 技能目录
  （或运行同步脚本写入 `.trae/skills/`）；Claude Code 运行 `--host claude`；WorkBuddy 运行
  `--host workbuddy`。
- **清单发现**：不能扫描目录的外部 Agent 仍读 `docs/integration/manifest.json` 的 `skills[]`
  （`path` 指向 `.agents/skills/...`，`refs` 自动列出仓内依据），或读集成指南 §6。
  manifest 只从真相源提取一次，适配副本不重复登记，避免同名双份。

## 3. 边界与维护

- 各宿主的技能目录约定可能演进；脚本只做薄适配，不把任何宿主目录写进 manifest 真相源。
- `--mode copy` 的适配是快照：改 `.agents/skills/` 后需重跑同步；`--check` 用于发现漂移。
- 同步脚本不会自动安装到用户主目录（`~/.claude/skills` 等），只处理仓库内适配；需要用户级
  安装时用 `--dest` 显式指定并自行确认。
- 未来新增 skill：只写进 `.agents/skills/<name>/SKILL.md`，不再落到宿主专属目录。

## 4. 验收

- 目录迁移后 `python3 scripts/gen_integration_manifest.py` 重新生成，`skills[].path` 全部为
  `.agents/skills/...`；`--check` 通过。
- `python3 scripts/sync_agent_skills.py --host all --check`（先运行一次同步）校验无漂移；
  适配目录被 git 忽略。
- `python3 scripts/check_docs.py` 校验核心文档与 ADR 的本地链接通过。