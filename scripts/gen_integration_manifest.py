#!/usr/bin/env python3
"""生成 docs/integration/manifest.json —— apiarist 对外集成的机器可读能力清单。

面向第三方工具 / agent IDE： RPC 方法目录与 skill 索引从源码**自动提取**（需运行 --check 校验），
connection / orchestration_flows / docs / task_card 为脚本内静态段（改动即改本脚本重生成）。

用法：
    python3 scripts/gen_integration_manifest.py           # 重新生成并写回
    python3 scripts/gen_integration_manifest.py --check   # 只校验在库文件是否漂移，漂移 exit 1

说明：
- --check 比对时忽略 generated_from（工作区常年脏，逐次提交号不同会造成假漂移）。
- 附带链接自检：docs/integration/README.md 与 manifest 内引用的仓库内路径必须存在。
- 不接入 pre-commit（五条门禁保持不变），供 CI / 派发前自查。
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DISPATCH_DIR = REPO / "crates" / "apiarist-core" / "src" / "endpoint" / "dispatch"
WS_RS = REPO / "crates" / "apiarist-core" / "src" / "endpoint" / "ws.rs"
SKILLS_DIR = REPO / ".agents" / "skills"
MANIFEST_PATH = REPO / "docs" / "integration" / "manifest.json"
GUIDE_PATH = REPO / "docs" / "integration" / "README.md"

# 带斜杠的方法名字面量：至少一个 "/"，段内小写字母数字下划线。
# 事件名（如 "scope.paused"）不含斜杠，天然不会误报。
SLASH_LITERAL = re.compile(r'"([A-Za-z_0-9]+(?:/[A-Za-z_0-9]+)+)"')

# 无斜杠 / dispatch 之外的方法，正则覆盖不到，显式登记（改动时同步维护）：
# - set_config_option：dispatch/set_config_option.rs 的 match 臂，方法名无斜杠；
#   无斜杠字面量里混着大量状态词（all/running/verified…），不做通用提取。
# - session/prompt、session/new：endpoint/ws.rs 里特判后 tokio::spawn，不走 dispatch。
EXTRA_METHODS = [
    ("set_config_option", "crates/apiarist-core/src/endpoint/dispatch/set_config_option.rs"),
    ("session/prompt", "crates/apiarist-core/src/endpoint/ws.rs"),
    ("session/new", "crates/apiarist-core/src/endpoint/ws.rs"),
]

REL = lambda p: Path(p).relative_to(REPO).as_posix()


def _git_commit() -> str:
    try:
        head = subprocess.run(
            ["git", "rev-parse", "--short", "HEAD"],
            cwd=REPO, capture_output=True, text=True, check=True,
        ).stdout.strip()
        dirty = subprocess.run(
            ["git", "status", "--porcelain"],
            cwd=REPO, capture_output=True, text=True, check=True,
        ).stdout.strip()
        return head + ("-dirty" if dirty else "")
    except (OSError, subprocess.CalledProcessError):
        return "unknown"


def extract_rpc_methods() -> list[dict]:
    """从 dispatch 域文件与 ws.rs 提取 RPC 方法名，按方法名排序去重。"""
    found: dict[str, str] = {}
    for path in sorted(DISPATCH_DIR.glob("*.rs")):
        if path.name == "mod.rs" or path.name.startswith("test_"):
            continue  # 测试文件里的探测串（如 "knowledge/other"）不是方法
        for method in SLASH_LITERAL.findall(path.read_text(encoding="utf-8")):
            found.setdefault(method, REL(path))
    for line in WS_RS.read_text(encoding="utf-8").splitlines():
        if "method ==" in line:
            for method in SLASH_LITERAL.findall(line):
                found.setdefault(method, REL(WS_RS))
    for method, source in EXTRA_METHODS:
        found.setdefault(method, source)
    return [
        {"method": m, "domain": m.split("/")[0], "source": s}
        for m, s in sorted(found.items())
    ]


def extract_skills() -> list[dict]:
    """解析 .agents/skills/*/SKILL.md（宿主无关真相源）的 frontmatter，refs 只保留仓库内真实存在的文件。"""
    ref_pat = re.compile(r"(?:docs|scripts|crates)/[A-Za-z0-9_./-]+\.(?:md|py|sh|rs|mjs)")
    skills = []
    for skill_md in sorted(SKILLS_DIR.glob("*/SKILL.md")):
        text = skill_md.read_text(encoding="utf-8")
        fm = re.match(r"^---\n(.*?)\n---\n", text, re.DOTALL)
        if fm is None:
            print(f"[警告] {REL(skill_md)} 缺少 frontmatter，跳过", file=sys.stderr)
            continue

        def field(name: str) -> str:
            m = re.search(rf"^{name}:\s*(.+)$", fm.group(1), re.MULTILINE)
            return m.group(1).strip() if m else ""

        refs = sorted({r for r in ref_pat.findall(text) if (REPO / r).exists()})
        skills.append({
            "name": field("name") or skill_md.parent.name,
            "description": field("description"),
            "path": REL(skill_md),
            "refs": refs,
        })
    return skills


# ---------------------------------------------------------------- 静态段 --

CONNECTION = {
    "summary": "内核只暴露一条 loopback WebSocket 通道；CLI / GUI / 第三方共用同一套方法名。",
    "cli": {
        "usage": "apiarist rpc <method> '<json-params>'",
        "note": "通用透传命令，自动拉起或复用内核，第三方 agent IDE 的最低成本接入路径。",
    },
    "websocket": {
        "discovery": "<data_dir>/endpoint.json（内容 {port, token, pid}，0600，运行期发现文件非配置）",
        "transport": "ws://127.0.0.1:<port>/ws（仅 loopback 明文，TLS 无）",
        "handshake": "首帧 {\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"token\":\"<token>\"}}；每次重连必须重读 endpoint.json",
        "frame": "UTF-8 JSON；请求 {jsonrpc,id,method,params}；错误码恒为 -32000，只能按中文 message 文本判定",
        "protocol_doc": "docs/design/tech/03-protocol-api.md",
    },
    "rust_crate": {
        "usage": "apiarist_core::client（Client 请求/响应；EventClient 多路复用订阅通知）",
        "note": "内核不区分对端是 GUI 还是 CLI。",
    },
}

ORCHESTRATION_FLOWS = {
    "note": "外部 agent 当 worker 的完整时序见 task_execution；方法参数细节以 dispatch 源码与 03-protocol-api.md 为准。",
    "scope_lifecycle": {
        "summary": "编排作用域（scope）生命周期。",
        "steps": [
            {"method": "orchestration/scope/list", "purpose": "列出全部编排作用域"},
            {"method": "orchestration/scope/create", "purpose": "创建编排作用域"},
            {"method": "orchestration/scope/update", "purpose": "编辑作用域配置"},
            {"method": "orchestration/scope/pause", "purpose": "暂停（不再派发新任务）"},
            {"method": "orchestration/scope/resume", "purpose": "恢复"},
            {"method": "orchestration/scope/stop", "purpose": "停止"},
            {"method": "orchestration/scope/takeover", "purpose": "接管他人持有的作用域"},
            {"method": "orchestration/scope/release", "purpose": "释放接管"},
            {"method": "orchestration/scope/delete", "purpose": "删除作用域"},
        ],
    },
    "task_execution": {
        "summary": "任务（task）执行时序：create → heartbeat → artifact → claim（完成声明）→ verdict；人工介入走 await/resume/answer。",
        "steps": [
            {"method": "orchestration/task/create", "purpose": "创建任务卡（描述、角色、模型、执行方式）"},
            {"method": "orchestration/task/list", "purpose": "列出任务及状态"},
            {"method": "orchestration/task/heartbeat", "purpose": "执行期间续租；停跳视为失联"},
            {"method": "orchestration/task/artifact", "purpose": "交付产物 / 执行收据"},
            {"method": "orchestration/task/claim", "purpose": "提交完成声明与证据，不是认领任务"},
            {"method": "orchestration/task/verdict", "purpose": "写入核对结论（verdict）"},
            {"method": "orchestration/task/await", "purpose": "任务等待人工输入时挂起"},
            {"method": "orchestration/task/resume", "purpose": "人工输入后恢复任务"},
            {"method": "orchestration/task/answer", "purpose": "回答人工节点提问"},
            {"method": "orchestration/task/cancel", "purpose": "取消任务"},
            {"method": "orchestration/task/retry", "purpose": "重试失败任务"},
        ],
    },
    "parallel_and_serial": {
        "summary": "并行 / 串行的组织方式：mode 决定 DAG 边，tasks[].deps 表达任意依赖，"
                   "concurrency 控制并行度，joinSemantics 决定 scope 收敛阈值。"
                   "由内核按依赖和并发额度调度。",
        "dag_modes": [
            {"mode": "fanout", "semantics": "无边，全部任务并行（默认）"},
            {"mode": "pipeline", "semantics": "线性链 0→1→2…，全串行；下游 worker 自动收到直接上游的完成声明与产物摘录，可接着做"},
            {"mode": "copilot", "semantics": "暂等同 fanout（留位，台账 D3）"},
            {"mode": "custom", "semantics": "tasks[].deps 显式声明上游任务下标，构成任意 DAG；入图前检环，成环整体拒绝（零写入）"},
        ],
        "gating": {
            "ready": "ready 集只含「全部上游 verified」的 pending 任务；无边任务恒 ready；其余留在 pending 等下一轮 tick",
            "failure_propagation": "上游 verified 才算活；failed / cancelled / skipped（含传递闭包）算死——传递不可达的 pending 下游被置 skipped 并逐个落 terminal 事件，保证 scope 收敛",
            "source": "crates/apiarist-core/src/orchestrator/gating.rs",
        },
        "concurrency": {
            "rule": "同一 scope 内 running 任务数达到 concurrency 上限后，ready 任务留到下一轮 tick 再启动",
            "human_nodes": "kind=human 决策节点不占并发额度、不起 worker，直接进 awaiting_input 等作答",
            "source": "crates/apiarist-core/src/orchestrator/tick.rs",
        },
        "dual_clock": {
            "lease": "租约（budget.leaseMs，默认 30s，夹紧 5s–60s）由心跳续期；到期走看门狗阶梯 normal → suspect → probe → cancelled（探针期短租约 2s）",
            "budget": "进度预算（budget.budgetMs，默认 18s，夹紧 5s–60s）在模型调用期间挂起；耗尽即 cancelled 并立即掐停执行循环",
            "awaiting": "等授权（task/await）预算挂起为 ∞、租约继续续期；awaiting_input（human）不发心跳，靠超时放行扫描",
            "source": "crates/apiarist-core/src/orchestrator/policy.rs::budget_limits、tick.rs",
        },
        "join_semantics": [
            {"semantics": "all", "rule": "全部任务 verified 才算 scope done（默认）"},
            {"semantics": "any", "rule": "至少 1 个 verified 即 done"},
            {"semantics": "quorum", "rule": "达到 budget.quorum 个（未配置则多数决 total/2+1）即 done"},
            {"note": "收敛判定在全部任务终态（verified|failed|cancelled|skipped）后执行；不满足阈值则 scope failed"},
        ],
        "upstream_context": "下游任务的 worker prompt 自动注入直接上游的完成声明（claim.text）与文本类产物摘录——串行链上传递上下文是机制内置的，不需要调用方搬运",
        "isolation": "scope 创建参数 isolation=worktree 时每个任务独享 git worktree（落 <data_dir>/worktrees/<projectId>/），并行任务互不踩文件；执行结束自动提交回任务分支，合并回主线仍须收件箱人工批准",
        "retry": "orchestration/task/retry 仅对 failed / cancelled 任务生效，epoch 推进（fencing：旧 worker 的迟到产物按 late_artifact 丢弃）",
    },
    "status_and_events": {
        "summary": "状态查询与事件账本。",
        "steps": [
            {"method": "orchestration/status", "purpose": "编排整体状态"},
            {"method": "orchestration/event/list", "purpose": "读取任务事件账本（只追加）"},
            {"method": "events/since", "purpose": "按游标增量拉取通知事件（WebSocket 订阅同源的轮询口）"},
            {"method": "orchestration/export", "purpose": "项目级导出（统一脱敏后）"},
            {"method": "orchestration/reset", "purpose": "重置编排状态"},
            {"method": "orchestration/roles/get", "purpose": "读取 worker 角色配置"},
            {"method": "orchestration/roles/set", "purpose": "写入 worker 角色配置"},
            {"method": "orchestration/chaos", "purpose": "混沌故障注入"},
            {"method": "orchestration/chaos/replay", "purpose": "从本项目事件日志回放"},
        ],
    },
    "schedule": {
        "summary": "定时作业（绑定行业包修订版本，项目级隔离）。",
        "steps": [
            {"method": "orchestration/schedule/list", "purpose": "列出定时作业"},
            {"method": "orchestration/schedule/create", "purpose": "创建（校验行业包与流程合法性）"},
            {"method": "orchestration/schedule/update", "purpose": "编辑（固定修订不可变）"},
            {"method": "orchestration/schedule/toggle", "purpose": "暂停 / 恢复（暂停不触发）"},
            {"method": "orchestration/schedule/run", "purpose": "手动触发一次"},
            {"method": "orchestration/schedule/tick", "purpose": "到期处理（调度器内部同用）"},
            {"method": "orchestration/schedule/delete", "purpose": "删除"},
        ],
    },
    "approval_and_isolation": {
        "summary": "审批与隔离：授权、收件箱、worktree。合并 / 敏感操作必须进收件箱人工批准。",
        "steps": [
            {"method": "permission/requests", "purpose": "列出待授权请求"},
            {"method": "permission/reply", "purpose": "答复授权请求（内核审批超时 300s，客户端超时必须严格大于它）"},
            {"method": "permission/list", "purpose": "已登记授权清单"},
            {"method": "permission/revoke", "purpose": "撤销授权（会话删除时级联撤销）"},
            {"method": "inbox/list", "purpose": "收件箱待决条目（worktree 合并、资产删除等）"},
            {"method": "inbox/count", "purpose": "待决计数"},
            {"method": "inbox/add", "purpose": "投递收件箱条目"},
            {"method": "inbox/decide", "purpose": "裁定单条（仅 pending → 终态）"},
            {"method": "inbox/decide_batch", "purpose": "批量裁定（非 pending 自动跳过）"},
            {"method": "worktree/probe", "purpose": "探测项目 git 可用性"},
            {"method": "worktree/add", "purpose": "为任务开隔离 worktree（落 <data_dir>/worktrees/<projectId>/）"},
            {"method": "worktree/list", "purpose": "列出 worktree 槽位"},
            {"method": "worktree/merge", "purpose": "申请合并（进收件箱审批，不直接改主线）"},
            {"method": "worktree/remove", "purpose": "回收槽位"},
        ],
    },
}

DOCS_INDEX = [
    {"path": "README.md", "role": "项目说明、私有配置与启动", "status": "入口"},
    {"path": "docs/README.md", "role": "文档地图与冲突裁决", "status": "入口"},
    {"path": "CONTRIBUTING.md", "role": "协作与编排校对模板", "status": "约定"},
    {"path": "docs/operations.md", "role": "使用与排障", "status": "运行"},
    {"path": "docs/requirements/development-guide.md", "role": "现行 FR / NFR 与开发追溯", "status": "基线"},
    {"path": "docs/requirements/ui-specification.md", "role": "原生界面与既有场景", "status": "现状快照"},
    {"path": "docs/requirements/ui-v2-contract.md", "role": "V2 目标与验收", "status": "DESIGN"},
    {"path": "docs/requirements/ui-v2.20.md", "role": "V2.20 设计定稿与操作步骤", "status": "DESIGN"},
    {"path": "docs/design/apiarist-ui-v2.20.html", "role": "V2.20 离线交互稿", "status": "DEMO"},
    {"path": "docs/requirements/ui-v2-handoff.md", "role": "UI 与知识投影开发交接", "status": "入口"},
    {"path": "docs/architecture.md", "role": "内核与客户端职责", "status": "基线"},
    {"path": "docs/design/tech/README.md", "role": "技术分册适用范围", "status": "入口"},
    {"path": "docs/decisions/0021-knowledge-verdict-w1.md", "role": "知识裁决范围", "status": "裁定"},
    {"path": "docs/decisions/0022-model-pairing.md", "role": "模型配对", "status": "裁定"},
    {"path": "docs/decisions/0023-portable-portal-form.md", "role": "便携形态和分阶段平台", "status": "裁定"},
    {"path": "docs/decisions/0024-knowledge-current-tree.md", "role": "当前知识树目标与实施边界", "status": "DESIGN"},
    {"path": "docs/decisions/0025-knowledge-identity.md", "role": "问题身份、出处与采纳", "status": "裁定"},
    {"path": "docs/decisions/0026-knowledge-publication.md", "role": "当前版发布与恢复", "status": "裁定"},
    {"path": "docs/decisions/0027-knowledge-visibility.md", "role": "共享读取与模型可见范围", "status": "裁定"},
    {"path": "docs/decisions/0028-knowledge-sharing.md", "role": "多 Spec 引用、拆并与导出", "status": "裁定"},
    {"path": "docs/design/tech/18-knowledge-current-tree.md", "role": "知识投影开发流程与回放验收", "status": "DESIGN"},
    {"path": "docs/research/knowledge-k05-acceptance.md", "role": "本机知识回读、采纳与发布 RPC", "status": "实测"},
    {"path": "docs/research/knowledge-k06-acceptance.md", "role": "会话知识授权 RPC 与出站复验", "status": "实测"},
    {"path": "docs/research/knowledge-k07-acceptance.md", "role": "编排知识授权 RPC 与多轮复验", "status": "实测"},
    {"path": "docs/research/knowledge-k08-acceptance.md", "role": "知识候选来源、会话授权与自动回放", "status": "实测"},
    {"path": "docs/research/knowledge-k09-acceptance.md", "role": "多 Spec 发布、引用与导出复验", "status": "实测"},
    {"path": "docs/research/knowledge-native-acceptance.md", "role": "原生知识工作流与授权复验", "status": "实测"},
    {"path": "docs/research/knowledge-live-acceptance.md", "role": "原生视图与真实内核联调", "status": "实测"},
    {"path": "docs/research/knowledge-reshape-acceptance.md", "role": "原生知识节点拆分与合并复验", "status": "实测"},
    {"path": "docs/research/knowledge-inbox-contract.md", "role": "未归类候选基线与反例", "status": "实测"},
    {"path": "docs/research/requirement-sources-acceptance.md", "role": "需求来源手动标记与关联复验", "status": "实测"},
    {"path": "docs/research/requirement-sources-native.md", "role": "原生需求来源与失效回包复验", "status": "实测"},
    {"path": "docs/research/workbench-v2-baseline.md", "role": "原生工作台切换与窄窗基线", "status": "实测"},
    {"path": "docs/design/tech/19-knowledge-k01.md", "role": "知识投影兼容矩阵与迁移预演", "status": "DESIGN"},
    {"path": "docs/design/tech/03-protocol-api.md", "role": "线协议：传输 / 帧 / 握手 / 方法契约 / 通知 / 错误", "status": "技术参考"},
    {"path": "docs/design/tech/07-tools-and-mcp.md", "role": "内建工具与 MCP 接入契约", "status": "技术参考"},
    {"path": "docs/design/tech/15-orchestration-domain.md", "role": "编排域：对象与表 / 状态机 / 双时钟 / 调度 / outbox", "status": "技术参考"},
    {"path": "docs/decisions/0002-host-and-protocol.md", "role": "宿主与协议裁定（ACP 单通道）", "status": "裁定"},
    {"path": "docs/decisions/0010-mcp-client-integration.md", "role": "MCP 客户端集成裁定", "status": "裁定"},
    {"path": "docs/decisions/0019-worktree-multi-agent-collaboration.md", "role": "产品运行时 worktree 多 agent 协作裁定", "status": "裁定"},
    {"path": "docs/decisions/0020-agent-execution-api.md", "role": "agent 执行 API 统一裁定（run_turn 唯一实现）", "status": "裁定"},
    {"path": "docs/design/git-worktree-isolation-spec.md", "role": "开发工作流层 worktree 隔离规范（仓外派卡用）", "status": "DESIGN"},
    {"path": "docs/design/worktree-collab-spec.md", "role": "产品运行时层 worktree 实现契约", "status": "DESIGN"},
    {"path": "docs/design/worker-execution-spec.md", "role": "worker 执行规范", "status": "DESIGN"},
    {"path": "docs/design/orch-task-granularity-spec.md", "role": "编排任务粒度规范", "status": "DESIGN"},
    {"path": "docs/design/local-model-delegation-prompt.md", "role": "本地模型社区发现与专项任务委派提示词（v2.2，DAG 波次并发）", "status": "DESIGN"},
    {"path": "docs/decisions/0033-local-model-delegation-routing-and-single-flight.md", "role": "本地双模型委派：角色绑定优先 / 内置 prompt / 推理闸门（D3/D4 由 ADR 0035 修订）", "status": "裁定"},
    {"path": "docs/decisions/0035-local-model-fleet-wave-concurrency.md", "role": "本地模型 fleet 波次并发：每波单模型 / 同模型 8 并发 / 按网关模型互斥", "status": "裁定"},
    {"path": "docs/design/rust-test-authoring-spec.md", "role": "Rust 测试编写规范（分层 / 命名 / 反模式）", "status": "DESIGN"},
    {"path": "docs/plugin-and-capability-boundary.md", "role": "插件 / Skill / MCP 能力边界设计稿", "status": "DESIGN"},
    {"path": "docs/decisions/0032-external-agent-service.md", "role": "对外 Agent 服务（本地 MCP stdio + machine-readable CLI）裁定", "status": "提案"},
    {"path": "docs/design/agent-service-architecture.md", "role": "对外 Agent 服务架构、生命周期与安全边界", "status": "DESIGN"},
    {"path": "docs/design/agent-service-contract.md", "role": "对外 Agent 服务 10 工具、信封、错误码契约", "status": "DESIGN"},
    {"path": "docs/design/agent-service-mcp.md", "role": "MCP stdio 接入与客户端配置", "status": "入口"},
    {"path": "docs/design/agent-service-usage.md", "role": "外部 Agent 调用闭环与运行限制", "status": "入口"},
    {"path": "docs/design/agent-service-acceptance.md", "role": "对外 Agent 服务实测验收与门禁记录", "status": "实测"},
    {"path": "docs/design/agent-service-test-cases.md", "role": "对外 Agent 服务用例清单与符合性", "status": "实测"},
    {"path": "docs/design/agent-service-traceability.md", "role": "对外 Agent 服务需求追踪", "status": "基线"},
    {"path": "docs/handoff/agent-service/README.md", "role": "对外 Agent 服务交接包与验收清单", "status": "入口"},
    {"path": "docs/handoff/agent-service/external-agent-prompt.md", "role": "外部 Agent 接入提示词（可直接投喂）", "status": "入口"},
    {"path": "docs/handoff/agent-service-review/README.md", "role": "对外 Agent 服务独立复核交接包（基线/能力矩阵/追踪表）", "status": "入口"},
    {"path": "docs/research/agent-service-efficiency.md", "role": "对外 Agent 服务成本与效率对照实测（需求 §14）", "status": "实测"},
    {"path": "AGENTS.md", "role": "agent 工作约定：红线 / 提交门禁 / 编码惯例", "status": "约定"},
]

TASK_CARD = {
    "source": "scripts/run_card.py + scripts/cards/*.json（62 文件 / 92 卡，字段为实测全集）",
    "note": "开发工作流层的任务卡协议：编排者写卡、本地模型执行、产出一律过五条门禁后才合入。与产品运行时编排（orchestration/* RPC）是两层，依据文档不同。",
    "fields": [
        {"name": "id", "meaning": "唯一卡号"},
        {"name": "crate", "meaning": "目标 crate"},
        {"name": "mode", "meaning": "patch（改代码）| analysis（只分析）"},
        {"name": "title", "meaning": "一句话标题"},
        {"name": "goal", "meaning": "唯一目标"},
        {"name": "goal_constraints", "meaning": "目标约束（不得越界做什么）"},
        {"name": "facts", "meaning": "现状证据"},
        {"name": "where", "meaning": "目标位置说明"},
        {"name": "read", "meaning": "要贴进 prompt 的源码窗口（按锚点切）"},
        {"name": "anchors", "meaning": "逐字锚点（命中次数必须为 1，否则整卡作废）"},
        {"name": "files_allow", "meaning": "文件白名单（护栏）"},
        {"name": "forbid", "meaning": "禁改清单 / 反模式"},
        {"name": "must_contain", "meaning": "产物必须包含的字面标记"},
        {"name": "blocks_hint", "meaning": "期望编辑块数提示"},
        {"name": "max_blocks", "meaning": "编辑块数上限"},
        {"name": "spec", "meaning": "规格说明"},
        {"name": "selfcheck", "meaning": "自检清单"},
        {"name": "dispatch_channel", "meaning": "派发通道标注"},
    ],
    "receipt_fields": [
        {"name": "changed_files", "meaning": "改动文件清单"},
        {"name": "edits", "meaning": "SEARCH/REPLACE 编辑块（SEARCH 逐字唯一命中）"},
        {"name": "verification", "meaning": "模型自述验证结果（仅参考，验收以门禁为准）"},
        {"name": "leftovers", "meaning": "遗留问题"},
    ],
    "endpoint_env": {
        "APIARIST_CARD_API": "OpenAI 兼容 chat/completions 端点",
        "APIARIST_CARD_MODEL": "私有服务返回的精确模型 ID，分工见 ADR 0022",
        "APIARIST_CARD_MAX_TOKENS": "默认 32768（含思考），显式设置也须为 32768",
    },
    "parallel_discipline": [
        "按冲突组分波调度：会改同一批文件的卡不在同一波派发，避免多文件编辑冲突",
        "并发卡各自开独立 worktree 与任务分支（分支 agent/<任务号>，worktree 落 <repo>/.worktrees/），操作手册见 docs/design/git-worktree-isolation-spec.md 与 .agents/skills/apiarist-worktree-isolation/",
        "执行 → 反审是串行接力：执行者与审查者必须是两个独立会话（默认不同模型），不得同会话自审",
        "共享 GPU 从并发 1 开始，不跨模型并发大批量；执行与反审分开",
        "按本批依赖图和写集分波，旧台账不是待派发命令",
    ],
}


def build_manifest() -> dict:
    return {
        "schema_version": 1,
        "generated_from": _git_commit(),
        "generator": "scripts/gen_integration_manifest.py（rpc / skills 自动提取，其余静态段）",
        "connection": CONNECTION,
        "rpc": extract_rpc_methods(),
        "orchestration_flows": ORCHESTRATION_FLOWS,
        "skills": extract_skills(),
        "docs": DOCS_INDEX,
        "task_card": TASK_CARD,
    }


def render(manifest: dict) -> str:
    return json.dumps(manifest, ensure_ascii=False, indent=2) + "\n"


# ---------------------------------------------------------------- 链接自检 --

LINK_CANDIDATE = re.compile(
    r"(?:docs|scripts|crates|\.agents|\.trae|\.githooks)/[A-Za-z0-9_./-]+"
    r"|\b(?:AGENTS|README)\.md\b"
)
MD_LINK = re.compile(r"\]\(([^)\s]+)\)")


def check_links() -> list[str]:
    """README 指南与 manifest 引用的仓库内路径必须存在。

    两类来源：正文里的仓相对路径字面量（含 file:/// 绝对链接折算）、
    Markdown 链接目标（相对指南所在目录解析，跳过 URL / 锚点）。
    """
    missing: list[str] = []

    def report(src: str, path: str) -> None:
        entry = f"{src}: {path}"
        if entry not in missing:
            missing.append(entry)

    for path in (GUIDE_PATH, MANIFEST_PATH):
        text = path.read_text(encoding="utf-8")
        for hit in LINK_CANDIDATE.findall(text):
            candidate = hit.removeprefix(f"file://{REPO}/")
            if not (REPO / candidate).exists():
                report(REL(path), candidate)
        for target in MD_LINK.findall(text):
            if target.startswith(("http://", "https://", "mailto:", "#")):
                continue
            clean = target.split("#")[0]
            if not clean:
                continue
            if not (path.parent / clean).resolve().exists():
                report(REL(path), target)
    return missing


def main() -> int:
    parser = argparse.ArgumentParser(description="生成 / 校验 docs/integration/manifest.json")
    parser.add_argument("--check", action="store_true", help="只校验漂移，不写文件；漂移 exit 1")
    args = parser.parse_args()

    manifest = build_manifest()
    rendered = render(manifest)

    if args.check:
        if not MANIFEST_PATH.exists():
            print(f"[漂移] {REL(MANIFEST_PATH)} 不存在，请先生成", file=sys.stderr)
            return 1
        old = json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))
        new = json.loads(rendered)
        old.pop("generated_from", None)
        new.pop("generated_from", None)
        if old != new:
            print("[漂移] manifest.json 与源码不一致，请运行 scripts/gen_integration_manifest.py 重新生成",
                  file=sys.stderr)
            return 1
        print("[通过] manifest.json 与源码一致")
    else:
        MANIFEST_PATH.parent.mkdir(parents=True, exist_ok=True)
        MANIFEST_PATH.write_text(rendered, encoding="utf-8")
        rpc = manifest["rpc"]
        domains = sorted({m["domain"] for m in rpc})
        print(f"[生成] {REL(MANIFEST_PATH)}：RPC 方法 {len(rpc)} 个（{len(domains)} 域）、"
              f"skill {len(manifest['skills'])} 个、文档索引 {len(manifest['docs'])} 条")

    if not GUIDE_PATH.exists():
        print(f"[警告] {REL(GUIDE_PATH)} 尚不存在，跳过指南链接自检", file=sys.stderr)
        return 0
    missing = check_links()
    if missing:
        print("[失败] 以下引用路径不存在：", file=sys.stderr)
        for item in missing:
            print(f"  - {item}", file=sys.stderr)
        return 1
    print("[通过] 引用路径自检")
    return 0


if __name__ == "__main__":
    sys.exit(main())
