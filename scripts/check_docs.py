"""Offline checks for active Markdown entry points, not historical evidence or UI behavior."""

from collections import Counter
import json
from pathlib import Path
import re
import sys
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parents[1]
GUIDE = "docs/requirements/development-guide.md"
TARGET = "docs/requirements/ui-v2-contract.md"
CORE = (
    "README.md", "AGENTS.md", "CONTRIBUTING.md", "docs/README.md",
    "docs/product.md", "docs/architecture.md", "docs/security.md",
    "docs/operations.md", "docs/design/tech/README.md", "docs/integration/README.md",
    "docs/requirements/ui-specification.md", GUIDE, TARGET,
)
REQ = r"(?:FR-[A-Z]+-\d{2}|NFR-[A-Z]+\d+)"
LINK = re.compile(r"\[[^\]\n]*\]\(([^)\s]+)\)")


def main():
    errors = []
    docs = {}
    links = 0
    for name in CORE:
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
    definitions = re.findall(rf"^\| ({REQ}|O\d+) \|", guide, re.M)
    overview = spec.partition("## 2.")[0]
    rows = re.findall(r"^\| (V2-\d+) \| (.*)$", overview, re.M)
    ids = {key for key, _ in rows}
    for key, count in Counter(definitions + [key for key, _ in rows]).items():
        if count > 1:
            errors.append(f"{key}: duplicate definition")
    if not rows or not definitions:
        errors.append("missing requirement or target rows")
    for key, row in rows:
        refs = set(re.findall(rf"\b{REQ}\b", row))
        if not refs or not refs.issubset(definitions):
            errors.append(f"{key}: missing or unknown requirements {sorted(refs.difference(definitions))}")
    for name in (GUIDE, TARGET, "CONTRIBUTING.md", "docs/requirements/ui-specification.md"):
        for key in re.findall(r"\bV2-\d+\b", docs.get(name, "")):
            if key not in ids:
                errors.append(f"{name}: unknown target {key}")
    for line in guide.splitlines():
        if line.startswith("| FR-") and ("| — |" in line or len(line.split("|")) < 7):
            errors.append(f"{line[:15]}: incomplete functional requirement")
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
    methods = set(re.findall(r"`([\w/]+/[\w/]+)`", mapping))
    if not methods or not methods.issubset(known):
        errors.append(f"missing RPC matrix or unknown methods: {sorted(methods - known)}")
    missing = ids.difference(re.findall(r"V2-\d+", mapping))
    if missing:
        errors.append(f"targets without RPC mapping: {sorted(missing)}")
    traced = set(re.findall(rf"\b{REQ}\b", overview))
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
