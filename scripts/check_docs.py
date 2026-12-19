"""Offline checks for entry points, technical chapters and ADRs, not runtime behavior."""

from collections import Counter
import json
from pathlib import Path
import re
import sys
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parents[1]
GUIDE = "docs/requirements/development-guide.md"
TARGET = "docs/requirements/ui-v2-contract.md"
PROTOTYPE = "docs/design/apiarist-ui-v2.20.html"
CORE = (
    "README.md", "AGENTS.md", "CONTRIBUTING.md", "docs/README.md",
    "docs/changes/README.md",
    "docs/product.md", "docs/architecture.md", "docs/security.md",
    "docs/operations.md", "docs/design/tech/README.md", "docs/integration/README.md",
    "docs/requirements/ui-specification.md", GUIDE, TARGET,
    "docs/requirements/ui-v2.20.md", "docs/requirements/ui-v2-handoff.md",
    "docs/history/ui-v2/README.md", "docs/research/ui-v2.20-prototype-audit.md",
)
REQ = r"(?:FR-[A-Z]+-\d{2}|NFR-[A-Z]+\d+)"
LINK = re.compile(r"\[[^\]\n]*\]\(([^)\s]+)\)")


def table_rows(body, pattern, width, errors):
    for line in body.splitlines():
        if not re.match(pattern, line):
            continue
        cells = [part.strip() for part in line.split("|")[1:-1]]
        if len(cells) != width or any(cell in {"", "—"} for cell in cells):
            errors.append(f"incomplete table row: {line[:40]}")
            continue
        yield cells


def check_matrix(guide, ids, errors):
    scenarios = ROOT / "crates/apiarist-view/tests/ui/scenarios"
    available = {p.name.split("-")[0] for p in scenarios.glob("*.json")}
    traced = set()
    matrix = guide.partition("## 9.")[2].partition("## 10.")[0]
    for domain, view, core, cases, _ in table_rows(matrix, r"^\| [A-Z]+ / ", 5, errors):
        traced.update("V2-" + n for n in domain.split(" / ")[1].split("、"))
        for crate, cell in (("view", view), ("core", core)):
            base = ROOT / f"crates/apiarist-{crate}/src"
            paths = re.findall(r"`([^`]+)`", cell)
            if not paths or any(Path(path).anchor or ".." in Path(path).parts or not any(base.glob(path))
                                for path in paths):
                errors.append(f"{domain}: missing {crate} path in {cell}")
        for part in cases.split("、"):
            match = re.fullmatch(r"(\d{2})(?:–(\d{2}))?", part)
            if not match:
                errors.append(f"{domain}: invalid scenario range {part}")
                continue
            start, end = int(match[1]), int(match[2] or match[1])
            if start > end or any(f"{i:02}" not in available for i in range(start, end + 1)):
                errors.append(f"{domain}: unknown scenario in {part}")
    if traced != ids:
        errors.append(f"development matrix target mismatch: {sorted(traced ^ ids)}")


def check_rpc(mapping, ids, known, errors):
    targets = Counter()
    methods = set()
    for label, cell, _ in table_rows(mapping, r"^\| V2-", 3, errors):
        targets.update(label.split("、"))
        for entry in cell.split("、"):
            match = re.fullmatch(r"`([\w/]+)`", entry)
            if not match or match[1] not in known:
                errors.append(f"{label}: missing or unknown method {entry}")
            else:
                methods.add(match[1])
    if targets != Counter(ids):
        errors.append(f"RPC targets missing or repeated: {targets - Counter(ids)}, {ids - targets.keys()}")
    return methods


def main():
    errors = []
    docs = {}
    links = 0
    chapters = sorted((*ROOT.glob("docs/design/tech/[0-9]*.md"), *ROOT.glob("docs/decisions/*.md")))
    for name in (*CORE, *(p.relative_to(ROOT).as_posix() for p in chapters)):
        path = ROOT / name
        if not path.is_file():
            errors.append(f"{name}: missing entry")
            continue
        docs[name] = body = path.read_text(encoding="utf-8")
        for raw in LINK.findall(re.sub(r"```.*?```", "", body, flags=re.S)):
            target = unquote(raw.split("#", 1)[0])
            if not target or target.startswith(("https://", "http://", "mailto:")):
                continue
            links += 1
            base = ROOT if target.startswith("/") else path.parent
            dest = (base / target.lstrip("/")).resolve()
            if ROOT not in dest.parents or not dest.exists():
                errors.append(f"{name}: missing or non-repository link: {target}")

    guide, spec = docs.get(GUIDE, ""), docs.get(TARGET, "")
    definitions = []
    for prefix, width in (("FR-", 5), ("NFR-", 3), (r"O\d", 4)):
        for key, *_ in table_rows(guide, rf"^\| {prefix}", width, errors):
            if not re.fullmatch(rf"{REQ}|O\d+", key):
                errors.append(f"{key}: invalid definition")
            definitions.append(key)
    overview = spec.partition("## 2.")[0]
    rows = list(table_rows(overview, r"^\| V2-", 5, errors))
    ids = {row[0] for row in rows}
    for key, count in Counter(definitions + [row[0] for row in rows]).items():
        if count > 1:
            errors.append(f"{key}: duplicate definition")
    if not rows or not all(any(k.startswith(prefix) for k in definitions) for prefix in ("FR-", "NFR-")):
        errors.append("missing requirement or target rows")
    html = (ROOT / PROTOTYPE).read_text(encoding="utf-8")
    anchors = set(re.findall(r"\b(?:function|const|let|var)\s+(\w+)", html))
    anchors.update(re.findall(r"""case ['"](\w+)['"]:""", html))
    for key, _, _, refs, cues in rows:
        if not re.fullmatch(r"V2-\d{2}", key):
            errors.append(f"{key}: invalid target")
        for ref in refs.split("、"):
            if not re.fullmatch(REQ, ref) or ref not in definitions:
                errors.append(f"{key}: unknown requirement {ref}")
        for cue in cues.split(" / "):
            if cue not in anchors:
                errors.append(f"{key}: unknown prototype reference {cue}")
    check_matrix(guide, ids, errors)
    for name in (GUIDE, TARGET, "CONTRIBUTING.md", "docs/requirements/ui-specification.md"):
        for key in re.findall(r"\bV2-\d+\b", docs.get(name, "")):
            if key not in ids:
                errors.append(f"{name}: unknown target {key}")
    for name, marker in (
        (TARGET, "目标规格"),
        ("docs/requirements/ui-specification.md", "现状快照"),
        ("docs/requirements/apiarist-requirements.md", "历史资料"),
        ("docs/decisions/0012-ubuntu-26-platform-pivot.md", "0023"),
    ):
        file = ROOT / name
        if not file.is_file() or marker not in file.read_text(encoding="utf-8")[:500]:
            errors.append(f"{name}: missing status marker {marker}")

    manifest = json.loads((ROOT / "docs/integration/manifest.json").read_text(encoding="utf-8"))
    known = {item["method"] for item in manifest["rpc"]}
    mapping = spec.partition("### 接口复用清单")[2].partition("## 3.")[0]
    methods = check_rpc(mapping, ids, known, errors)
    traced = set(re.findall(r"\bN?FR-[A-Za-z0-9-]+", overview))
    if not traced.issubset(definitions):
        errors.append(f"unknown overview references: {sorted(traced.difference(definitions))}")
    unmapped = {key for key in definitions if key.startswith("FR-")} - traced
    if unmapped:
        errors.append(f"functional requirements absent from V2 overview: {sorted(unmapped)}")
    index = docs.get("docs/integration/README.md", "")
    for entry in manifest["docs"]:
        label = f"| [{entry['path']}]"
        suffix = f"| {entry['role']} | {entry['status']} |"
        if not any(row.startswith(label) and row.endswith(suffix) for row in index.splitlines()):
            errors.append(f"integration index mismatch: {entry['path']}")
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    fr = sum(key.startswith("FR-") for key in definitions)
    nfr = sum(key.startswith("NFR-") for key in definitions)
    print(f"OK: {len(docs)} entries, {links} local links, {fr} FR, {nfr} NFR, "
          f"{len(rows)} V2 targets, {len(methods)} RPC references")
    return 0


if __name__ == "__main__":
    sys.exit(main())
