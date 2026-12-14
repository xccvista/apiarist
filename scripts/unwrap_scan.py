#!/usr/bin/env python3
"""扫描 Rust 生产代码中的 panic 点（unwrap / expect / panic! / unreachable! / todo!）。

为什么要写这个脚本，而不是一行 grep：

1. **必须排除测试代码**。仓库里既有独立的 `tests/` 目录与 `test_*.rs` 文件，
   也有内联在源文件末尾的 `#[cfg(test)] mod tests { ... }`。后者用 grep 无法区分，
   会把大量测试里的 unwrap 算成生产 panic 点（实测差 3 倍以上）。
2. **必须区分"真能 panic"和"形式上是 unwrap"**。`Mutex::lock()` 的 unwrap
   在锁没毒化时等价于 `?`；`serde_json::to_string(&literal)` 对自建结构不会失败。
   这两类仍要收敛，但处理方式不同（前者 `unwrap_or_else(|e| e.into_inner())`，
   后者换不可失败 API 或加注释说明）。
3. **要能作为门禁**。`--gate` 模式下生产 panic 点 > 0 就 exit 1，用于 CI。

用法：
    python3 scripts/unwrap_scan.py                 # 按文件汇总，按数量降序
    python3 scripts/unwrap_scan.py --detail <文件>  # 列出该文件每一处
    python3 scripts/unwrap_scan.py --json          # 机器可读
    python3 scripts/unwrap_scan.py --gate          # 门禁模式，非零即失败
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# panic 点的正则。注意 `.unwrap()` 也匹配 `Option::unwrap()` 之外的
# `unwrap_or` / `unwrap_or_else` / `unwrap_or_default` —— 这些**不 panic**，
# 必须显式排除，否则统计虚高（仓库里这三类约 90 处，全是有意的兜底）。
PANIC_PATTERNS = [
    ("unwrap", re.compile(r"\.unwrap\(\s*\)")),
    ("expect", re.compile(r"\.expect\(")),
    ("panic", re.compile(r"\bpanic!\(")),
    ("unreachable", re.compile(r"\bunreachable!\(")),
    ("todo", re.compile(r"\b(?:todo|unimplemented)!\(")),
]

# 这些不是 panic 点，是安全兜底。用来从行匹配里剔除。
SAFE_CALLS = re.compile(
    r"\.unwrap_or\b|\.unwrap_or_else\b|\.unwrap_or_default\b|"
    r"unwrap_err\(|expect_err\("
)


def _is_test_cfg(line: str) -> bool:
    """识别 `#[cfg(test)]` 及其变体（`#[cfg(all(test, unix))]` 等）。

    注意排除 `#[cfg(not(test))]` —— 那是「非测试」分支，属于生产代码。
    """
    s = line.strip()
    if not s.startswith("#[cfg"):
        return False
    if "not(test)" in s.replace(" ", ""):
        return False
    return re.search(r"\btest\b", s) is not None


def _is_test_only_file(src: str) -> bool:
    """文件级 `#![cfg(test)]` 内部属性：整个文件只在测试编译，非生产代码。

    典型如 crate 级测试夹具模块（`src/testkit/mod.rs`）。这类文件不在
    `is_test_file` 的路径/命名约定内，但内容纯属测试，必须排除。
    """
    for line in src.split("\n"):
        s = line.strip()
        if not s:
            continue
        if s.startswith("//") or s.startswith("/*!") or s.startswith("*") or s.startswith("//!"):
            continue
        if s.startswith("#![cfg") and re.search(r"\btest\b", s) and "not(test)" not in s.replace(" ", ""):
            return True
        break  # 第一条非注释/非空语句不是该属性 → 非测试专用文件
    return False


def strip_cfg_test(src: str) -> str:
    """把 `#[cfg(test)]` 修饰的模块整体挖空（保留行号，换成空行）。

    只处理两种形态：`#[cfg(test)] mod x;`（外部文件，本文件无代码）与
    `#[cfg(test)] mod x { ... }`（内联，需要花括号配对）。花括号配对时
    跳过字符串与行注释里的括号，避免被 `"{"` 这类字面量带偏。
    """
    lines = src.split("\n")
    out = list(lines)
    i = 0
    while i < len(lines):
        if not _is_test_cfg(lines[i]):
            i += 1
            continue
        # 找到属性后的第一条 mod 声明（中间允许有 doc 注释/其他属性）
        j = i + 1
        while j < len(lines) and (
            lines[j].strip().startswith("//") or lines[j].strip().startswith("#[")
        ):
            j += 1
        if j >= len(lines) or not re.match(r"\s*(?:pub\s+)?mod\s+\w+", lines[j]):
            i += 1
            continue
        if lines[j].rstrip().endswith(";"):
            for k in range(i, j + 1):
                out[k] = ""
            i = j + 1
            continue
        # 内联模块：从 mod 行的 `{` 开始配对
        depth = 0
        started = False
        k = j
        while k < len(lines):
            line = _strip_strings_and_comments(lines[k])
            depth += line.count("{") - line.count("}")
            if "{" in line:
                started = True
            out[k] = ""
            if started and depth <= 0:
                break
            k += 1
        for m in range(i, j):
            out[m] = ""
        i = k + 1
    return "\n".join(out)


def _strip_strings_and_comments(line: str) -> str:
    """去掉行内字符串字面量与 `//` 注释，只留结构字符，供花括号计数用。"""
    line = re.sub(r'"(?:[^"\\]|\\.)*"', '""', line)
    line = re.sub(r"'(?:[^'\\]|\\.)*'", "''", line)
    idx = line.find("//")
    if idx >= 0:
        line = line[:idx]
    return line


def is_test_file(path: Path) -> bool:
    """独立测试文件：路径含 /tests/ 目录，或任一级目录 / 文件名以 tests 约定命名。

    目录约定：`tests/`、`tests_*`（如 `ui/tests_harness/`，由父级 `#[cfg(test)]`
    声明的纯测试模块目录）——与文件名的 `tests_*` / `*_tests.rs` 约定同源。
    """
    parts = path.parts
    if any(p == "tests" or p.startswith("tests_") for p in parts):
        return True
    name = path.name
    return (
        name == "tests.rs"
        or name.startswith("test_")
        or name.startswith("tests_")
        or name.endswith("_tests.rs")
    )


def scan_file(path: Path) -> list[dict]:
    src = path.read_text(encoding="utf-8", errors="replace")
    if _is_test_only_file(src):
        return []
    body = strip_cfg_test(src)
    hits = []
    for lineno, line in enumerate(body.split("\n"), start=1):
        stripped = line.strip()
        if stripped.startswith("//"):
            continue
        for kind, pat in PANIC_PATTERNS:
            if pat.search(line):
                # 命中 panic 正则但同时命中安全兜底 → 只保留真正的 panic 匹配
                if SAFE_CALLS.search(line) and not _has_real_panic(line):
                    continue
                hits.append(
                    {
                        "kind": kind,
                        "line": lineno,
                        "text": stripped[:160],
                    }
                )
                break
    return hits


def _has_real_panic(line: str) -> bool:
    """一行里同时有 `unwrap_or` 和 `.unwrap()` 时，确认是不是真有裸 unwrap。"""
    return bool(
        re.search(r"\.unwrap\(\s*\)", line)
        or re.search(r"\.expect\(", line)
        or re.search(r"\bpanic!\(", line)
    )


def walk() -> dict[Path, list[dict]]:
    result: dict[Path, list[dict]] = {}
    for path in sorted(ROOT.glob("crates/*/src/**/*.rs")):
        if not path.is_file() or is_test_file(path.relative_to(ROOT)):
            continue
        hits = scan_file(path)
        if hits:
            result[path.relative_to(ROOT)] = hits
    return result


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--detail", metavar="FILE", help="列出单个文件的所有 panic 点")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--gate", action="store_true", help="有生产 panic 点即 exit 1")
    ap.add_argument("--top", type=int, default=0, help="只显示前 N 个文件")
    args = ap.parse_args()

    if args.detail:
        path = ROOT / args.detail
        if not path.exists():
            sys.exit(f"文件不存在: {path}")
        hits = scan_file(path)
        for h in hits:
            print(f"{h['line']:>5}  {h['kind']:<12} {h['text']}")
        print(f"\n共 {len(hits)} 处")
        return 0

    found = walk()
    total = sum(len(v) for v in found.values())

    if args.json:
        print(
            json.dumps(
                {
                    "total": total,
                    "files": {
                        str(k): {"count": len(v), "hits": v} for k, v in found.items()
                    },
                },
                ensure_ascii=False,
                indent=2,
            )
        )
        return 0 if (not args.gate or total == 0) else 1

    kind_total: dict[str, int] = {}
    for hits in found.values():
        for h in hits:
            kind_total[h["kind"]] = kind_total.get(h["kind"], 0) + 1

    rows = sorted(found.items(), key=lambda kv: (-len(kv[1]), str(kv[0])))
    if args.top:
        rows = rows[: args.top]

    print(f"{'计数':>5}  {'文件'}")
    print("-" * 70)
    for path, hits in rows:
        print(f"{len(hits):>5}  {path}")
    print("-" * 70)
    print(f"{total:>5}  合计（{len(found)} 个文件）")
    print("按类型：" + "  ".join(f"{k}={v}" for k, v in sorted(kind_total.items())))

    if args.gate:
        if total:
            print(f"\n门禁失败：生产代码仍有 {total} 处 panic 点", file=sys.stderr)
            return 1
        print("\n门禁通过：生产代码零 panic 点")
    return 0


if __name__ == "__main__":
    sys.exit(main())
