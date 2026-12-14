#!/usr/bin/env python3
"""让本地模型为「按行数硬切」产生的编号文件提议职责化文件名（P2 改名卡）。

模型没有文件读取能力，所以「读代码」由本脚本代做：把每个文件的结构清单
（模块文档首行 + 顶层类型 + enum 变体 + impl 方法名）压缩成一份 inventory
塞进提示词，模型只负责回一张改名表。

用法:
    python3 scripts/propose_renames.py --list
    python3 scripts/propose_renames.py --group cli-args            # 出方案，不落盘
    python3 scripts/propose_renames.py --group cli-args --apply    # 按方案 git mv
    python3 scripts/propose_renames.py --group cli-args --apply --dry-run

铁律：
- 只改名，**不移动代码**（移动属另一类卡，混在一起无法回退）。
- 方案要过 `_validate()`：snake_case、唯一、不含编号/占位词（misc/other/part）。
- `--apply` 会先要求工作树干净，改名后校验 `grep` 残留为 0，再 `cargo check`。
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
API = os.environ.get("APIARIST_CARD_API", "http://localhost:8000/v1/chat/completions")
MODEL = os.environ.get("APIARIST_CARD_MODEL", "qwen3.8-27b")
MAX_TOKENS = int(os.environ.get("APIARIST_RENAME_MAX_TOKENS", "8000"))
OUT_DIR = ROOT / "target" / "renames"

# 组名 → (目录, 文件 glob 列表, 是否只取「真·数字后缀」文件)
GROUPS: dict[str, tuple[str, list[str], bool]] = {
    "cli-args": ("crates/apiarist-cli/src/args", ["args_*.rs"], False),
    "cli-cmd": ("crates/apiarist-cli/src/commands", ["knowledge_*.rs", "industry_*.rs"], False),
    "dispatch": ("crates/apiarist-core/src/endpoint/dispatch", ["*_[0-9].rs"], True),
    "state": ("crates/apiarist-core/src/state", ["*_[0-9].rs"], True),
    "view-misc": ("crates/apiarist-view/src/ui/app", ["misc_*.rs"], False),
    "view-panels": (
        "crates/apiarist-view/src/ui/app",
        ["industry_*.rs", "orchestration_*.rs", "knowledge_*.rs",
         "session_*.rs", "composer_*.rs", "asset_*.rs"],
        True,
    ),
}

# 不允许作为文件名的占位词（出现即视为「换了名字但没换信息量」）
FORBIDDEN = {
    "misc", "other", "others", "part", "rest", "etc", "tmp", "temp", "misc_extra",
    # 顺序词：把 _1 换成 _first 是同义改写，信息量为零
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth",
}
# 文件名里出现这些片段也算违规（如 industry_dispatch_first）
FORBIDDEN_IN_NAME = ("_first", "_second", "_third", "_fourth", "_fifth", "_sixth")
NAME_RE = re.compile(r"^[a-z][a-z0-9_]*\.rs$")

SYSTEM = """你是资深 Rust 项目结构专家，只做一件事：给文件起「一看名字就知道它装什么」的新文件名。

硬约束：
1. 只输出严格 JSON，不要解释、不要 Markdown 代码块。
2. 文件名用 snake_case，以 .rs 结尾，禁止数字后缀（_1、_2）、禁止 misc/other/part/rest/tmp 这类占位词。
3. 命名依据只能是给定的结构清单：里面出现的命令域、RPC 前缀、UI 面板名、数据结构名。
4. 一个文件里如果有多个不相干的域，用能覆盖它们的上位词（例如 `root`、`cli_common`），不要硬凑一个错误的细分名。
5. 新名字必须在该组内唯一，且不能和目录里已存在的其它文件重名（清单会给出）。
6. 不要建议移动代码、不要建议合并文件、不要建议拆文件——只给「旧文件名 → 新文件名」。
7. 如果清单给出了「处理的 RPC/方法」，文件名必须概括这些方法的**功能**（如 session_lifecycle / project_crud / knowledge_card），
   严禁用 first/second/third 这类顺序词把 _1/_2 换个写法——那等于没改名。

输出格式：
{"files":[{"old":"args_1.rs","new":"command.rs","reason":"一句话中文理由，指出依据是哪些类型/命令域"}]}"""


# ------------------------------------------------------------------ inventory

def enum_variants(lines: list[str], start: int) -> list[str]:
    """从 enum 声明行之后收集变体名（缩进 4 的大驼峰词），遇到顶格 else 停。"""
    out: list[str] = []
    depth = 0
    for line in lines[start:]:
        stripped = line.strip()
        if stripped.startswith("//"):
            continue
        depth += line.count("{") - line.count("}")
        m = re.match(r"^    ([A-Z][A-Za-z0-9_]*)\s*[{,(]", line)
        if m and depth > 0:
            out.append(m.group(1))
        if depth <= 0 and out:
            break
    return out


def inventory(path: Path) -> str:
    lines = path.read_text(encoding="utf-8").splitlines()
    doc = ""
    for line in lines:
        if line.startswith("//!"):
            doc = line[3:].strip()
            break
    items: list[str] = []
    cur_impl = ""
    for i, line in enumerate(lines):
        if line.startswith("impl "):
            m = re.search(r"for\s+(\w+)", line) or re.search(r"impl(?:<[^>]*>)?\s+(\w+)", line)
            cur_impl = m.group(1) if m else ""
            continue
        m = re.match(
            r"^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(fn|struct|enum|trait|type|const|static)\s+(\w+)",
            line,
        )
        if m:
            kind, name = m.groups()
            if kind == "enum":
                vs = enum_variants(lines, i)
                shown = ", ".join(vs[:14]) + (" …" if len(vs) > 14 else "")
                items.append(f"enum {name}（{len(vs)} 变体）: {shown}")
            else:
                items.append(f"{kind} {name}")
            continue
        m = re.match(r"^    (?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)", line)
        if m and cur_impl:
            items.append(f"impl {cur_impl} :: {m.group(1)}")
    if not items:
        items = ["（无顶层项）"]
    # 分派类文件的真正语义在「它处理哪些方法」上，不能只看顶层类型
    methods = sorted(set(re.findall(r'"([a-z_0-9]+(?:/[a-z_0-9]+)+)"', "\n".join(lines))))
    if methods:
        shown = ", ".join(methods[:24]) + (" …" if len(methods) > 24 else "")
        items.insert(0, f"处理的 RPC/方法（{len(methods)} 个）: {shown}")
    head = "\n".join(items[:40])
    if len(items) > 40:
        head += f"\n…（另有 {len(items) - 40} 项省略）"
    return f"### {path.name} — {len(lines)} 行\n//! {doc}\n{head}"


def collect(group: str) -> tuple[Path, list[Path]]:
    directory, patterns, numbered_only = GROUPS[group]
    base = ROOT / directory
    files: list[Path] = []
    for pat in patterns:
        files.extend(sorted(base.glob(pat)))
    files = [f for f in files if f.is_file() and not f.name.endswith("mod.rs")]
    if numbered_only:
        files = [f for f in files if re.search(r"_\d+\.rs$", f.name)]
    return base, files


# ----------------------------------------------------------------- API 调用

def call_model(user: str) -> str:
    body = json.dumps(
        {
            "model": MODEL,
            "messages": [
                {"role": "system", "content": SYSTEM},
                {"role": "user", "content": user},
            ],
            "max_tokens": MAX_TOKENS,
            "temperature": 0.1,
        }
    ).encode()
    req = urllib.request.Request(
        API, data=body, headers={"Content-Type": "application/json"}, method="POST"
    )
    with urllib.request.urlopen(req, timeout=240) as resp:
        data = json.load(resp)
    msg = data["choices"][0]["message"]
    text = (msg.get("content") or "").strip()
    if not text:
        text = (msg.get("reasoning_content") or "").strip()
    return text


def parse_json(text: str) -> dict:
    text = re.sub(r"^```[a-z]*\n?|\n?```$", "", text.strip())
    start, end = text.find("{"), text.rfind("}")
    if start < 0 or end < start:
        sys.exit(f"模型没有返回 JSON，原始输出：\n{text[:800]}")
    try:
        return json.loads(text[start : end + 1])
    except json.JSONDecodeError as e:
        sys.exit(f"模型返回的 JSON 解析失败（{e}），原始输出：\n{text[:800]}")


# ------------------------------------------------------------------ 校验

def validate(plan: dict, files: list[Path], base: Path) -> list[dict]:
    rows = plan.get("files") or []
    olds = {f.name for f in files}
    existing = {p.name for p in base.iterdir() if p.is_file()}
    seen: set[str] = set()
    problems: list[str] = []
    for r in rows:
        old, new = r.get("old", ""), r.get("new", "")
        if old not in olds:
            problems.append(f"未知旧文件：{old}")
        if not NAME_RE.match(new):
            problems.append(f"{old} → {new}：不是 snake_case .rs")
        stem_new = new.split(".")[0]
        if stem_new in FORBIDDEN or any(bad in stem_new for bad in FORBIDDEN_IN_NAME):
            problems.append(f"{old} → {new}：用了占位词/顺序词（等于没改名）")
        if new in seen:
            problems.append(f"{old} → {new}：新名重复")
        if new in existing and new != old:
            problems.append(f"{old} → {new}：与目录内已有文件重名")
        seen.add(new)
    missing = olds - {r.get("old") for r in rows}
    for m in sorted(missing):
        problems.append(f"方案漏了这个文件：{m}")
    if problems:
        print("方案有问题，不落盘：", file=sys.stderr)
        for p in problems:
            print("  - " + p, file=sys.stderr)
        sys.exit(2)
    return rows


# ------------------------------------------------------------------ apply

def sh(cmd: list[str], check: bool = True) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, cwd=ROOT, text=True, capture_output=True, check=check)


def stem(name: str) -> str:
    return name[:-3] if name.endswith(".rs") else name


def apply(rows: list[dict], base: Path, dry: bool) -> None:
    dirty = sh(["git", "status", "--porcelain"]).stdout.strip()
    if dirty:
        sys.exit(f"工作树不干净，先提交或还原：\n{dirty}")
    parent_mod = base / "mod.rs"
    if not parent_mod.exists():
        sys.exit(f"找不到父模块声明 {parent_mod}")
    mod_text = parent_mod.read_text(encoding="utf-8")

    moves = [(r["old"], r["new"]) for r in rows if r["old"] != r["new"]]
    print(f"准备改名 {len(moves)} 个文件（parent={parent_mod.relative_to(ROOT)}）")
    for old, new in moves:
        rel_old = (base / old).relative_to(ROOT)
        rel_new = (base / new).relative_to(ROOT)
        print(f"  {rel_old}  →  {rel_new}")
        if dry:
            continue
        sh(["git", "mv", str(rel_old), str(rel_new)])

    # 父 mod.rs 里的 mod / use 声明
    for old, new in moves:
        o, n = stem(old), stem(new)
        mod_text = re.sub(rf"(?<![A-Za-z0-9_]){re.escape(o)}(?![A-Za-z0-9_])", n, mod_text)
    if not dry:
        parent_mod.write_text(mod_text, encoding="utf-8")

    # 全仓残留检查
    leftovers: list[str] = []
    for old, _ in moves:
        o = stem(old)
        hit = sh(["grep", "-rln", "--include=*.rs", o, "crates/"], check=False).stdout.strip()
        for line in hit.splitlines():
            if line and not line.endswith(f"args/{old}") and not line.endswith(f"/{old}"):
                leftovers.append(f"{o} 仍出现在 {line}")
    if leftovers:
        print("警告：以下位置仍引用旧模块名（请人工确认）：", file=sys.stderr)
        for l in leftovers:
            print("  - " + l, file=sys.stderr)
    if dry:
        print("\n--dry-run：未改动任何文件")
        return

    print("\n编译检查 …")
    r = sh(["cargo", "check", "--workspace", "--message-format=short"], check=False)
    if r.returncode != 0:
        sys.exit(f"cargo check 失败：\n{r.stdout[-3000:]}\n{r.stderr[-2000:]}")
    print("cargo check OK")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--list", action="store_true", help="列出可派发的组")
    ap.add_argument("--group", help="组名")
    ap.add_argument("--apply", action="store_true", help="按已保存方案执行 git mv")
    ap.add_argument("--dry-run", action="store_true", help="只打印，不落盘")
    args = ap.parse_args()

    if args.list:
        for name, (d, pats, _) in GROUPS.items():
            _, files = collect(name)
            print(f"{name:12s} {len(files):3d} 个文件  {d}  {pats}")
        return

    if not args.group:
        sys.exit("需要 --group 或 --list")
    if args.group not in GROUPS:
        sys.exit(f"未知组 {args.group}，可用：{', '.join(GROUPS)}")

    base, files = collect(args.group)
    if not files:
        sys.exit(f"组 {args.group} 没有匹配到文件（目录 {base}）——是否已改完名？")
    out_json = OUT_DIR / f"{args.group}.json"

    if args.apply:
        if not out_json.exists():
            sys.exit(f"还没有方案：{out_json}，先跑一次不带 --apply 的")
        plan = json.loads(out_json.read_text(encoding="utf-8"))
        rows = validate(plan, files, base)
        apply(rows, base, args.dry_run)
        return

    print(f"组 {args.group}: {len(files)} 个文件，正在生成 inventory …")
    inv = "\n\n".join(inventory(f) for f in files)
    existing = sorted(p.name for p in base.iterdir() if p.is_file())
    user = (
        f"目录：{base.relative_to(ROOT)}\n"
        f"目录里已有的其它文件（不能重名）：{', '.join(existing)}\n\n"
        f"需要改名的文件结构清单：\n\n{inv}\n\n"
        f"给上面这 {len(files)} 个文件各起一个职责化文件名，只回 JSON。"
    )

    text = call_model(user)
    plan = parse_json(text)
    rows = validate(plan, files, base)

    print(f"\n{'旧文件名':<28}{'新文件名':<28}理由")
    print("-" * 100)
    for r in rows:
        print(f"{r['old']:<28}{r['new']:<28}{r.get('reason', '')}")

    if args.dry_run:
        print("\n--dry-run：不保存方案")
        return
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    out_json.write_text(json.dumps(plan, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"\n方案已保存：{out_json.relative_to(ROOT)}")
    print(f"确认无误后执行：python3 scripts/propose_renames.py --group {args.group} --apply")


if __name__ == "__main__":
    main()
