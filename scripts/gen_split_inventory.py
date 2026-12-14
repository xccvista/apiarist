#!/usr/bin/env python3
"""生成 docs/design/rust-split-inventory.md：方法级拆分清单。"""
import collections
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parents[1]
CRATES = ROOT / "crates"
OUT = ROOT / "docs/design/rust-split-inventory.md"

FN = re.compile(r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)\s*\(")
IMPL = re.compile(
    r"^(?:pub(?:\([^)]*\))?\s+)?impl(?:<[^>]*>)?\s+([\w:]+(?:\s+for\s+[\w:]+)?)"
)


def clean(line: str) -> str:
    line = re.sub(r'"(?:\\.|[^"\\])*"', '""', line)
    line = re.sub(r"'(?:\\.|[^'\\])*'", "''", line)
    return re.sub(r"/\*.*?\*/", "", line.split("//")[0])


def length_at(lines: list[str], start: int) -> int:
    level = 0
    opened = False
    for j in range(start - 1, len(lines)):
        s = clean(lines[j])
        level += s.count("{") - s.count("}")
        if level > 0:
            opened = True
        if opened and level <= 0:
            return j - start + 2
    return 1


def scan(path: pathlib.Path, impls: set[str] | None = None):
    lines = path.read_text(errors="replace").splitlines()
    impl = ""
    res = []
    for i, line in enumerate(lines):
        m = IMPL.match(line)
        if m:
            impl = m.group(1)
        f = FN.match(line)
        if f and (impls is None or impl in impls):
            res.append((f.group(2), i + 1, length_at(lines, i + 1)))
    return lines, res


def cross_called(lines, defs):
    calls = collections.Counter(re.findall(r"\bself\.(\w+)\(", "\n".join(lines)))
    return {n for n in defs if calls[n] >= 1}


def view_target(n: str, _line: int = 0) -> str:
    x = n.lower()
    if x == "new":
        return "app/init.rs"
    if x.startswith("render_") or x == "render":
        if "industry" in x or "toolgen" in x:
            return "view/industry/render.rs"
        if "knowledge" in x or x.startswith("render_kn"):
            return "view/knowledge/render.rs"
        if "asset" in x:
            return "view/assets/render.rs"
        if any(k in x for k in ("orchestr", "scope", "chaos", "reset", "create_panel")):
            return "view/orchestration/render.rs"
        if "inbox" in x:
            return "view/inbox.rs"
        if "audit" in x:
            return "view/audit.rs"
        if "capabilit" in x or x.startswith("cap_"):
            return "view/capabilities.rs"
        if "setting" in x or "permission" in x:
            return "view/settings.rs"
        if "new_session" in x or "session_project" in x:
            return "view/modal.rs"
        if any(k in x for k in ("session", "inspector", "changes", "logs", "diff", "tab")):
            return "view/sessions/render.rs"
        if any(k in x for k in ("modal", "palette", "slash")):
            return "view/modal.rs"
        if "project" in x or "rebind" in x:
            return "view/project.rs"
        if "archive" in x:
            return "view/archive.rs"
        if "model" in x:
            return "view/models.rs"
        if "doc" in x:
            return "view/doc.rs"
        if "kernel" in x:
            return "view/kernel.rs"
        return "view/render.rs"
    if any(k in x for k in ("kn_", "spec", "snapshot", "card", "knowledge")):
        return "app/knowledge.rs"
    if any(k in x for k in ("industry", "toolgen", "ind_")):
        return "app/industry.rs"
    if "asset" in x:
        return "app/asset.rs"
    if any(k in x for k in ("orchestr", "scope", "task_", "chaos", "reset", "schedule")):
        return "app/orchestration.rs"
    if "inbox" in x:
        return "app/inbox.rs"
    if "audit" in x:
        return "app/audit.rs"
    if "cap_" in x or "capabilit" in x:
        return "app/capability.rs"
    if any(k in x for k in ("setting", "config", "permission", "auth_mode")):
        return "app/settings.rs"
    if "project" in x or "rebind" in x:
        return "app/project.rs"
    if any(k in x for k in ("draft", "send", "composer", "cancel_run", "cycle_")):
        return "app/composer.rs"
    if any(k in x for k in ("model", "endpoint", "profile", "online", "sandbox")):
        return "app/model.rs"
    if "change" in x:
        return "app/changes.rs"
    if any(k in x for k in ("palette", "slash")):
        return "app/palette.rs"
    if any(k in x for k in ("modal", "doc_tab")):
        return "app/modal.rs"
    if any(k in x for k in ("session", "message", "activate", "load_messages", "end_session")):
        return "app/session.rs"
    if "inspector" in x or "tab" in x:
        return "app/inspector.rs"
    return "app/misc.rs"


def state_target(n: str, line: int) -> str:
    x = n.lower()
    if line >= 6490:
        return "state/tests/" + (
            "knowledge.rs"
            if any(k in x for k in ("kn_", "spec", "snapshot", "source", "card"))
            else "domain.rs"
        )
    if any(k in x for k in ("migration", "schema", "init_schema", "version", "backup", "restrict_")):
        return "state/migrations.rs"
    if any(k in x for k in ("map_", "from_row", "_select", "columns", "_field", "sha256")):
        return "state/mappers.rs"
    if any(k in x for k in ("session", "message")):
        return "state/sessions.rs"
    if "project" in x:
        return "state/projects.rs"
    if any(k in x for k in ("industry", "pack", "draft", "revision")):
        return "state/industry.rs"
    if "audit" in x:
        return "state/audit.rs"
    if "change" in x:
        return "state/changes.rs"
    if any(k in x for k in ("perm", "grant", "scope")):
        return "state/permissions.rs"
    if any(k in x for k in ("endpoint", "client")):
        return "state/clients.rs"
    if "capab" in x:
        return "state/capabilities.rs"
    if "asset" in x:
        return "state/assets.rs"
    if any(k in x for k in ("kn_", "knowledge", "spec", "snapshot", "source", "card", "requirement", "link")):
        return "state/knowledge.rs"
    if any(k in x for k in ("schedule", "task", "orchestr", "event")):
        return "state/orchestration.rs"
    if "inbox" in x:
        return "state/inbox.rs"
    if "mcp" in x:
        return "state/mcp.rs"
    if "intent" in x or "write" in x:
        return "state/write_intent.rs"
    return "state/misc.rs"


def cli_target(n: str) -> str:
    x = n.lower()
    if x == "main":
        return "main.rs"
    groups = [
        ("session", "session"), ("project", "project"),
        ("orch", "orchestration"), ("scope", "orchestration"), ("task", "orchestration"),
        ("asset", "asset"), ("knowledge", "knowledge"), ("industry", "industry"),
        ("inbox", "inbox"), ("audit", "audit"), ("capability", "capability"),
        ("write_intent", "write_intent"), ("chain", "chain"),
        ("schedule", "schedule"), ("settings", "settings"),
    ]
    for key, target in groups:
        if key in x:
            return f"commands/{target}.rs"
    return "commands/misc.rs"


def table(out, rows, target):
    out.append("| 方法 | 起始行 | 长度 | 目标文件 | 可见性 |\n|---|---:|---:|---|---|\n")
    for n, s, length in sorted(rows, key=lambda r: r[1]):
        flag = "需pub(crate)" if n in target[1] else "私有"
        out.append(f"| `{n}` | {s} | {length} | `{target[0](n, s)}` | {flag} |\n")


def main() -> None:
    out = [
        "# Rust 拆分方法清单（自动生成）\n\n",
        "> 由 `scripts/gen_split_inventory.py` 生成；数据来源：行级括号计数。\n",
        "> 目标文件为**初始桶**；累计 > 299 行时按同域二次拆分。\n",
        "> 「需pub(crate)」表示被 `self.方法()` 调用，分散后按需提升可见性。\n\n",
    ]
    p = CRATES / "apiarist-view/src/main.rs"
    lines, rows = scan(p, {"ApiaristView", "Render for ApiaristView"})
    out.append(f"## 1. `apiarist-view/src/main.rs`（{len(lines)} 行）\n\n")
    table(out, rows, (view_target, cross_called(lines, {n for n, _, _ in rows})))

    p = CRATES / "apiarist-core/src/state.rs"
    lines, rows = scan(p, {"Store"})
    out.append(f"\n## 2. `apiarist-core/src/state.rs`（{len(lines)} 行）\n\n")
    table(out, rows, (state_target, cross_called(lines, {n for n, _, _ in rows})))

    p = CRATES / "apiarist-cli/src/main.rs"
    lines = p.read_text(errors="replace").splitlines()
    rows = []
    for i, line in enumerate(lines):
        if re.match(r"^(?:async\s+)?fn\s+\w+\s*\(", line):
            n = FN.match(line).group(2)
            rows.append((n, i + 1, length_at(lines, i + 1)))
    out.append(f"\n## 3. `apiarist-cli/src/main.rs`（{len(lines)} 行）\n\n")
    out.append("| 函数 | 起始行 | 长度 | 目标文件 |\n|---|---:|---:|---|\n")
    for n, s, length in sorted(rows, key=lambda r: r[1]):
        out.append(f"| `{n}` | {s} | {length} | `cli/{cli_target(n)}` |\n")

    p = CRATES / "apiarist-core/src/endpoint.rs"
    seg = p.read_text(errors="replace").splitlines()[255:3380]
    pat = re.compile(r'^\s*"([^"]+)"\s*=>')
    arms = [pat.match(l).group(1) for l in seg if pat.match(l)]
    counts = collections.Counter(a.split("/")[0] for a in arms)
    out.append("\n## 4. `endpoint::dispatch` 分支分布（实测）\n\n")
    out.append(
        f"> 共 {len(arms)} 个 match 分支、{len(set(arms))} 个唯一方法名、"
        f"{len(counts)} 个前缀（含 `_apiarist/*` 内部方法 {counts['_apiarist']} 个）。\n\n"
    )
    out.append("| 前缀 | 分支数 | 目标分派文件 |\n|---|---:|---|\n")
    for key, value in counts.most_common():
        tgt = (
            "dispatch/internal.rs"
            if key == "_apiarist"
            else "dispatch/misc.rs"
            if key in ("set_config_option", "events", "kernel", "sandbox", "settings", "draft", "write-intent")
            else f"dispatch/{key}.rs"
        )
        out.append(f"| `{key}` | {value} | `endpoint/{tgt}` |\n")
    out.append("\n> `orchestration` 需再拆为 scope/task/schedule/event/other.rs；`industry` 按需拆 packs/toolgen/governance.rs。\n")
    OUT.write_text("".join(out))
    print(f"generated {OUT} ({OUT.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
