#!/usr/bin/env python3
"""效率台账生成器（mcode 吸收点 D5 的最小 harness，见 docs/design/mcode-absorption-spec.md §9.1）。

只读 apiarist 内核 SQLite 库，把编排派发的真实任务逐个聚合成台账行：
输入/输出 tokens、模型请求数、工具调用数与错误数、墙钟时长。
不写库、不改库——连接一律 `mode=ro`。

数据口径（以库内实际字段为准，不报未测量的量）：
- 任务：tasks 表按 created_at 排序；worker 会话以 name == "worker: <任务标题>" 关联
  （一任务可能有多个会话，如取消后重派）。
- tokens：messages 表 role='assistant' 且 usage_json 非空的行；
  输入 = prompt_tokens（另列 cached_tokens），输出 = completion_tokens
  （另列 reasoning_tokens，含在 completion 内）。
- 模型请求数 = 上述带 usage 的 assistant 消息数。
- 工具调用数 = role='tool' 消息数；工具错误数 = 其 tool_json.ok 为 false 的行数。
- 墙钟 = tasks.updated_at - created_at（毫秒时间戳，秒级展示）。
- 轮数：库内无独立轮次字段，不测量、不登记数值。

用法：
    python3 scripts/efficiency_ledger.py                # 打印 markdown 到 stdout
    python3 scripts/efficiency_ledger.py --out 台账.md   # 写文件
    python3 scripts/efficiency_ledger.py --db 路径 --project 项目id
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
from pathlib import Path

DEFAULT_DB = Path.home() / ".apiarist" / "apiarist.db"

# 分类按任务标题关键词（顺序敏感：先命中先归类）。
# 「改代码」标志词排最前：避免 test_orchestration 之类测试模块名被误归「编排」、
# globset 依赖名被误归「检索」；其余全归改代码。
CATEGORY_RULES = (
    ("改代码", ("整改", "拆分", "用例", "单测", "test_", "依赖", "登记")),
    ("检索", ("检索", "grep", "glob")),
    ("编排", ("编排", "orch", "worktree")),
    ("改代码", ()),  # 兜底类
)


def classify(title: str) -> str:
    low = title.lower()
    for name, keywords in CATEGORY_RULES:
        if not keywords:
            continue
        if any(k in low for k in keywords):
            return name
    return "改代码"


def connect(db_path: Path) -> sqlite3.Connection:
    if not db_path.exists():
        sys.exit(f"错误：数据库不存在：{db_path}")
    return sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)


def fetch_tasks(con: sqlite3.Connection, project_id: str | None) -> list[dict]:
    sql = (
        "SELECT id, title, model, status, verdict, created_at, updated_at"
        " FROM tasks"
    )
    args: tuple = ()
    if project_id:
        sql += " WHERE project_id = ?"
        args = (project_id,)
    sql += " ORDER BY created_at"
    cols = (
        "id", "title", "model", "status", "verdict",
        "created_at", "updated_at",
    )
    return [dict(zip(cols, row)) for row in con.execute(sql, args)]


def fetch_task_usage(con: sqlite3.Connection, title: str) -> dict:
    """聚合一任务名下全部 worker 会话的消息用量。"""
    row = con.execute(
        """
        SELECT
          SUM(CASE WHEN m.role = 'assistant' AND m.usage_json IS NOT NULL
                   THEN 1 ELSE 0 END),
          COALESCE(SUM(json_extract(m.usage_json, '$.prompt_tokens')), 0),
          COALESCE(SUM(json_extract(m.usage_json,
                     '$.prompt_tokens_details.cached_tokens')), 0),
          COALESCE(SUM(json_extract(m.usage_json, '$.completion_tokens')), 0),
          COALESCE(SUM(json_extract(m.usage_json,
                     '$.completion_tokens_details.reasoning_tokens')), 0),
          SUM(CASE WHEN m.role = 'tool' THEN 1 ELSE 0 END),
          SUM(CASE WHEN m.role = 'tool'
                   AND json_extract(m.tool_json, '$.ok') = 0
                   THEN 1 ELSE 0 END)
        FROM messages m
        WHERE m.session_id IN (
          SELECT id FROM sessions
          WHERE kind = 'worker' AND name = 'worker: ' || ?
        )
        """,
        (title,),
    ).fetchone()
    calls, prompt, cached, completion, reasoning, tools, tool_err = row
    return {
        "requests": int(calls or 0),
        "prompt": int(prompt or 0),
        "cached": int(cached or 0),
        "completion": int(completion or 0),
        "reasoning": int(reasoning or 0),
        "tools": int(tools or 0),
        "tool_errors": int(tool_err or 0),
    }


def fmt_wall(created_ms: int, updated_ms: int) -> str:
    secs = max(0, (updated_ms - created_ms)) / 1000.0
    if secs < 120:
        return f"{secs:.0f}s"
    return f"{secs / 60:.1f}min"


def fmt_tokens(n: int) -> str:
    if n >= 1000:
        return f"{n / 1000:.1f}k"
    return str(n)


def render(tasks: list[dict], usages: dict[str, dict], db_path: Path,
           project_id: str | None) -> str:
    lines = [
        "| 任务 | 分类 | 终态 | 判定 | 请求数 | 输入 tokens（缓存） | 输出 tokens（思考） |"
        " 工具调用 | 工具错误 | 墙钟 |",
        "| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    totals = {"requests": 0, "prompt": 0, "cached": 0, "completion": 0,
              "reasoning": 0, "tools": 0, "tool_errors": 0}
    for task, usage in zip(tasks, usages):
        wall = fmt_wall(task["created_at"], task["updated_at"])
        verdict = task["verdict"] or "—"
        lines.append(
            f"| {task['title']} | {classify(task['title'])} | {task['status']} "
            f"| {verdict} | {usage['requests']} "
            f"| {fmt_tokens(usage['prompt'])}（{fmt_tokens(usage['cached'])}） "
            f"| {fmt_tokens(usage['completion'])}（{fmt_tokens(usage['reasoning'])}） "
            f"| {usage['tools']} | {usage['tool_errors']} | {wall} |"
        )
        for key in totals:
            totals[key] += usage[key]
    lines.append(
        f"| **合计（{len(tasks)} 任务）** | — | — | — | **{totals['requests']}** "
        f"| **{fmt_tokens(totals['prompt'])}（{fmt_tokens(totals['cached'])}）** "
        f"| **{fmt_tokens(totals['completion'])}（{fmt_tokens(totals['reasoning'])}）** "
        f"| **{totals['tools']}** | **{totals['tool_errors']}** | — |"
    )
    scope = project_id or "全部项目"
    header = (
        "# 效率台账（mcode 吸收点 D5 最小 harness）\n\n"
        f"> 由 `scripts/efficiency_ledger.py` 从内核库只读生成：`{db_path}`\n"
        f"> 任务范围：`{scope}` · 固定任务集 = 下表全部任务（重跑脚本即刷新）\n"
        "> 口径与未测量项见文末「口径登记」。**本表只记事实，不做收益结论**；\n"
        "> 收益判定需按规格 §9.1 建「吸收前/后」两臂对照后另行登记。\n"
    )
    footer = (
        "\n## 口径登记\n\n"
        "- **tokens**：messages 表 assistant 行的 `usage_json`；输入 = prompt_tokens，"
        "缓存命中 = prompt_tokens_details.cached_tokens；输出 = completion_tokens，"
        "其中思考 = completion_tokens_details.reasoning_tokens（含在输出内）。\n"
        "- **请求数** = 带 usage 的 assistant 消息数（一次模型调用一条）。\n"
        "- **工具调用 / 错误** = role='tool' 消息数 / 其中 `tool_json.ok = false` 的行数。\n"
        "- **墙钟** = tasks.updated_at − created_at（含排队与审批等待，纯执行时长未单列）。\n"
        "- **未测量**：轮数（库内无独立轮次字段）、token 单价与成本、"
        "会话外主通道（非编排 worker）的用量。不报未测量的量。\n"
        "- **质量门（非劣性判定）**：规格 §9.1 要求预注册 margin + 配对 bootstrap CI，"
        "MVP 阶段**未实施**——待固定任务集扩到 10–20 个且覆盖四类后再落地。\n"
        "- 分类按标题关键词（改代码标志词优先，防测试模块名/依赖名误归类）："
        "检索（grep/glob/检索）、编排（编排/orch/worktree）、其余归改代码；"
        "长会话类暂无法从标题判定，未单列。\n"
    )
    return "\n".join([header, "", *lines, footer]) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="生成 apiarist 编排任务效率台账（只读）")
    parser.add_argument("--db", type=Path, default=DEFAULT_DB, help="内核 SQLite 库路径")
    parser.add_argument("--project", default=None, help="只统计指定 project_id 的任务")
    parser.add_argument("--out", type=Path, default=None, help="输出 markdown 文件（缺省打到 stdout）")
    args = parser.parse_args()

    con = connect(args.db)
    try:
        tasks = fetch_tasks(con, args.project)
        usages = [fetch_task_usage(con, t["title"]) for t in tasks]
    finally:
        con.close()
    if not tasks:
        sys.exit("错误：未找到任务（检查 --project 或库路径）")

    doc = render(tasks, usages, args.db, args.project)
    if args.out:
        args.out.write_text(doc, encoding="utf-8")
        print(f"已写入 {args.out}（{len(tasks)} 任务）")
    else:
        print(doc, end="")


if __name__ == "__main__":
    main()