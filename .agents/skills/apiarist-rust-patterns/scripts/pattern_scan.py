#!/usr/bin/env python3
"""apiarist-rust-patterns skill 的机器校验脚本。

把 skill references/anti-patterns.md 中「可机械判定」的规则子集固化为扫描，
与仓内门禁脚本（check_rs_lines.sh / unwrap_scan.py）同文化：
ERROR = 硬性规则违规（--gate 时退出码 1）；WARN = 存量债/需人工复核（不阻断）。

判定不了的规则（模式选型是否得当、拆分是否按职责、纯搬移校验等）仍走人工，
见 SKILL.md「校验与规范」一节的分工表。

用法：
    python3 .agents/skills/apiarist-rust-patterns/scripts/pattern_scan.py          # 只扫描报告
    python3 .agents/skills/apiarist-rust-patterns/scripts/pattern_scan.py --gate   # 有 ERROR 即退出 1
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

# ---------------------------------------------------------------- 常量与登记

# AGENTS.md §2 登记的 8 处平台 FFI unsafe 所在文件。新增 unsafe 必须先登记再改这里，
# 并向用户单独说明（AGENTS.md 红线）。
UNSAFE_REGISTRY = {
    "crates/apiarist-core/src/client/job.rs",
    "crates/apiarist-core/src/client/guard.rs",
    "crates/apiarist-core/src/client/ensure.rs",
    "crates/apiarist-core/src/runtime/mod.rs",
    "crates/apiarist-view/src/ui/lifecycle.rs",
}

# 锁毒化恢复策略唯一允许落笔的文件（AGENTS.md §3：只写在 sync_ext）。
SYNC_EXT = "crates/apiarist-core/src/sync_ext.rs"

# AGENTS.md §3 禁止的杂物间文件名与编号名。
BANNED_FILE_NAMES = {"misc.rs", "helpers.rs", "utils.rs"}
NUMBERED_FILE_RE = re.compile(r"_\d+\.rs$")

# 依赖回潮：AGENTS.md §2 —— thiserror 已删除不得加回；日志走自带 logger。
BANNED_DEPS_RE = re.compile(r"^\s*(thiserror|tracing|tracing-\w+|env_logger)\s*=")

# 零容忍反模式（anti-patterns.md §4/§5/§7），生产与测试代码都不允许。
ZERO_TOLERANCE = [
    (re.compile(r"\btransmute\b"), "E4 transmute（用 to_le_bytes/as/str::from_utf8 替代）"),
    (
        re.compile(r"Arc<\s*(?:[a-zA-Z_][a-zA-Z0-9_]*::)*(RefCell|Cell)<"),
        "E4 Arc<RefCell/Cell>（RefCell 非 Sync）",
    ),
    (re.compile(r"deny\(\s*warnings\s*\)"), "E4 #[deny(warnings)]（门禁层用 -D warnings）"),
    (re.compile(r"assert!\(\s*true\s*\)"), "E4 assert!(true)（删掉）"),
    (re.compile(r"assert!\(\s*false\s*\)"), "E4 assert!(false)（用 unreachable!）"),
    (re.compile(r"Box<dyn\s+(std::error::)?Error>"), "E4 Box<dyn Error> 进公开 API"),
    (re.compile(r"\bconst\s+\w+\s*:\s*Atomic"), "E4 const Atomic（每处引用生成独立实例，用 static）"),
]

# 手写锁毒化恢复：unwrap_or_else 闭包里取 into_inner（Cursor 的 buf.into_inner() 不命中）。
LOCK_RECOVERY_RE = re.compile(r"unwrap_or_else\([^)]*into_inner")

# too_many_arguments 豁免必须带「字段集为何不重合」论证注释（AGENTS.md §3）。
TOO_MANY_ALLOW_RE = re.compile(r"#\[allow\(clippy::too_many_arguments\)\]")
JUSTIFY_KEYWORD = "不重合"

# rgb 字面量色值（十六进制或小数/十进制开头）；rgb(NAMED) 属存量债不在这里报。
RGB_LITERAL_RE = re.compile(r"rgb\(\s*(?:0[xX][0-9a-fA-F]|[0-9])")

# async fn 体内的同步 I/O（anti-patterns.md §2）。
ASYNC_BLOCKING_RE = re.compile(r"std::fs::|std::thread::sleep|(?<!tokio::)thread::sleep\(")
ASYNC_FN_RE = re.compile(r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?async fn ")
OTHER_FN_RE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:fn|struct|enum|impl|mod)\s")

LET_UNDERSCORE_RE = re.compile(r"\blet _ = ")


# ---------------------------------------------------------------- 工具函数

def find_repo_root() -> Path:
    """从脚本位置向上找 Cargo.toml 定位仓根。"""
    here = Path(__file__).resolve()
    for parent in here.parents:
        if (parent / "Cargo.toml").is_file():
            return parent
    print("FATAL: 未找到仓根（向上未发现 Cargo.toml）", file=sys.stderr)
    sys.exit(2)


def iter_rs_files(root: Path):
    """遍历 crates/ 下全部 .rs，产出 (相对路径, 是否测试文件, 行列表)。"""
    for path in sorted((root / "crates").rglob("*.rs")):
        rel = path.relative_to(root).as_posix()
        is_test = (
            "/tests/" in f"/{rel}"
            or Path(rel).name.startswith("test")
            or "_tests.rs" in Path(rel).name
            or "/tests_" in rel
        )
        try:
            lines = path.read_text(encoding="utf-8").splitlines()
        except (OSError, UnicodeDecodeError):
            continue
        yield rel, is_test, lines


# ---------------------------------------------------------------- 规则实现

def scan_naming(errors, root: Path):
    """E1 命名：杂物间名 / 编号名。"""
    for path in sorted((root / "crates").rglob("*.rs")):
        rel = path.relative_to(root).as_posix()
        name = path.name
        if name in BANNED_FILE_NAMES:
            errors.append(f"E1 杂物间命名：{rel}（按职责/表归属改名）")
        elif NUMBERED_FILE_RE.search(name):
            errors.append(f"E1 编号命名：{rel}（P2 已清零，不得回退）")


def scan_lock_recovery(errors, rel: str, lines):
    """E2 手写锁恢复：策略只写在 sync_ext。"""
    if rel == SYNC_EXT:
        return
    for i, ln in enumerate(lines, 1):
        if LOCK_RECOVERY_RE.search(ln):
            errors.append(f"E2 手写锁毒化恢复：{rel}:{i}（改用 sync_ext 的 lock_recover）")


def scan_banned_deps(errors, root: Path):
    """E3 依赖回潮：thiserror / tracing / env_logger。"""
    manifests = [root / "Cargo.toml", *sorted((root / "crates").glob("*/Cargo.toml"))]
    for manifest in manifests:
        if not manifest.is_file():
            continue
        rel = manifest.relative_to(root).as_posix()
        for i, ln in enumerate(manifest.read_text(encoding="utf-8").splitlines(), 1):
            if BANNED_DEPS_RE.match(ln):
                errors.append(f"E3 依赖回潮：{rel}:{i}（{ln.strip()}）")


def scan_zero_tolerance(errors, rel: str, is_test: bool, lines):
    """E4 零容忍反模式。"""
    for i, ln in enumerate(lines, 1):
        stripped = ln.strip()
        if stripped.startswith("//"):
            continue  # 注释里的示例不算
        for pattern, msg in ZERO_TOLERANCE:
            if pattern.search(ln):
                errors.append(f"{msg}：{rel}:{i}")


def scan_unsafe_registry(errors, rel: str, lines):
    """E5 新增 unsafe：登记清单之外的文件。"""
    if rel in UNSAFE_REGISTRY:
        return
    for i, ln in enumerate(lines, 1):
        if re.search(r"\bunsafe\b", ln) and not ln.strip().startswith("//"):
            errors.append(f"E5 未登记 unsafe：{rel}:{i}（须登记进 AGENTS.md §2 并写 SAFETY 论证）")


def scan_too_many_errors(errors, rel: str, lines):
    """E6 too_many_arguments 豁免缺论证注释。"""
    for i, ln in enumerate(lines, 1):
        if TOO_MANY_ALLOW_RE.search(ln):
            window = "\n".join(lines[max(0, i - 13): i - 1])
            if JUSTIFY_KEYWORD not in window:
                errors.append(
                    f"E6 too_many_arguments 豁免缺论证：{rel}:{i}"
                    f"（注释须写明字段集为何不重合）"
                )


def scan_async_blocking(warnings, rel: str, is_test: bool, lines):
    """W1 async fn 体内同步 I/O（启发式，需人工复核 CLI/收尾等无害语境）。"""
    if is_test:
        return
    in_async = False
    async_indent = 0
    for i, ln in enumerate(lines, 1):
        m = ASYNC_FN_RE.match(ln)
        if m:
            in_async = True
            async_indent = len(m.group(1))
            continue
        if in_async and OTHER_FN_RE.match(ln):
            indent = len(ln) - len(ln.lstrip())
            if indent <= async_indent:
                in_async = False
        if in_async and ASYNC_BLOCKING_RE.search(ln):
            warnings.append(f"W1 async 内同步 I/O（复核是否需 spawn_blocking）：{rel}:{i}")


def scan_rgb_literals(warnings, rel: str, lines):
    """W2 rgb 字面量色值（存量债盘点；新代码禁止，见 AGENTS.md §3）。"""
    for i, ln in enumerate(lines, 1):
        if RGB_LITERAL_RE.search(ln):
            warnings.append(f"W2 rgb 字面量色值：{rel}:{i}")


def scan_let_underscore(warnings, rel: str, is_test: bool, lines):
    """W3 let _ = 缺邻近注释（口径：前一行或行尾有 //）。"""
    if is_test:
        return
    for i, ln in enumerate(lines, 1):
        if not LET_UNDERSCORE_RE.search(ln):
            continue
        inline = "//" in ln.split("let _ =", 1)[-1]
        prev = lines[i - 2] if i >= 2 else ""
        if not inline and "//" not in prev:
            warnings.append(f"W3 let _ = 缺静默原因注释：{rel}:{i}")


# ---------------------------------------------------------------- 主流程

def main() -> int:
    parser = argparse.ArgumentParser(description="apiarist-rust-patterns 机器校验")
    parser.add_argument("--gate", action="store_true", help="有 ERROR 即退出 1")
    args = parser.parse_args()

    root = find_repo_root()
    errors: list[str] = []
    warnings: list[str] = []

    scan_naming(errors, root)
    scan_banned_deps(errors, root)

    for rel, is_test, lines in iter_rs_files(root):
        scan_lock_recovery(errors, rel, lines)
        scan_zero_tolerance(errors, rel, is_test, lines)
        scan_unsafe_registry(errors, rel, lines)
        scan_too_many_errors(errors, rel, lines)
        scan_async_blocking(warnings, rel, is_test, lines)
        scan_rgb_literals(warnings, rel, lines)
        scan_let_underscore(warnings, rel, is_test, lines)

    print("== apiarist-rust-patterns 机器校验 ==")
    for item in errors:
        print(f"[ERROR] {item}")
    for item in warnings:
        print(f"[WARN] {item}")

    warn_groups: dict[str, int] = {}
    for item in warnings:
        warn_groups[item.split(" ", 1)[0]] = warn_groups.get(item.split(" ", 1)[0], 0) + 1
    group_summary = "，".join(f"{k}×{v}" for k, v in sorted(warn_groups.items()))
    print(f"\n汇总：ERROR {len(errors)} 项" + (f"；WARN {group_summary}" if warnings else ""))

    if args.gate and errors:
        print("门禁：FAIL（ERROR 未清零；WARN 为存量债盘点，不阻断）")
        return 1
    if args.gate:
        print("门禁：PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
