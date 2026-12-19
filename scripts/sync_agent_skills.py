#!/usr/bin/env python3
"""把仓内唯一的 Agent Skill 真相源同步到各外部 Agent 的默认技能目录。

真相源固定为 `.agents/skills/`（Agent Skills 开放规范约定的跨工具目录）。
`.claude/skills/`、`.workbuddy/skills/`、`.trae/skills/` 等宿主专属目录只是
本地适配层，不承载第二份真相源，也不应提交重复副本；它们由本脚本按需生成，
并已列入 .gitignore。Codex 项目级原生读取 `.agents/skills/`，无需适配目录。

用法：
    python3 scripts/sync_agent_skills.py --host all
    python3 scripts/sync_agent_skills.py --host claude --mode copy
    python3 scripts/sync_agent_skills.py --host workbuddy --mode link
    python3 scripts/sync_agent_skills.py --dest .cursor/skills --mode copy
    python3 scripts/sync_agent_skills.py --host all --check
"""

from __future__ import annotations

import argparse
import filecmp
import os
import shutil
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
CANONICAL = REPO / ".agents" / "skills"
HOST_DIRS = {
    "claude": REPO / ".claude" / "skills",
    "trae": REPO / ".trae" / "skills",
    "workbuddy": REPO / ".workbuddy" / "skills",
}
NATIVE_HOSTS = {
    "codex": "Codex 项目级原生读取 .agents/skills，无需适配目录",
}


def skill_dirs(root: Path) -> list[Path]:
    if not root.is_dir():
        return []
    return sorted(p for p in root.iterdir() if p.is_dir() and (p / "SKILL.md").is_file())


def display_path(path: Path) -> str:
    try:
        return str(path.relative_to(REPO))
    except ValueError:
        return str(path)


def same_tree(left: Path, right: Path) -> bool:
    """比较两棵目录树的相对路径与文件内容；忽略空目录差异。"""
    if not right.is_dir():
        return False
    left_files = sorted(p.relative_to(left) for p in left.rglob("*") if p.is_file())
    right_files = sorted(p.relative_to(right) for p in right.rglob("*") if p.is_file())
    if left_files != right_files:
        return False
    return all(
        filecmp.cmp(left / rel, right / rel, shallow=False) for rel in left_files
    )


def copy_host(dest: Path) -> list[str]:
    """覆盖同步真相源里的同名 skill，保留宿主目录里的其它 skill。"""
    notes: list[str] = []
    dest.mkdir(parents=True, exist_ok=True)
    for src_skill in skill_dirs(CANONICAL):
        target = dest / src_skill.name
        if target.is_symlink() or target.is_file():
            target.unlink()
        elif target.is_dir():
            shutil.rmtree(target)
        shutil.copytree(src_skill, target)
        notes.append(f"  copy {src_skill.name} -> {display_path(target)}")
    return notes


def points_to_canonical(dest: Path) -> bool:
    try:
        return dest.resolve() == CANONICAL.resolve()
    except OSError:
        return False


def link_host(dest: Path) -> list[str]:
    """把宿主 skill 根目录链接到 .agents/skills；Windows 退化为目录联接。"""
    if dest.exists() or dest.is_symlink():
        if points_to_canonical(dest):
            return [f"  link 已存在 {display_path(dest)} -> .agents/skills"]
        raise SystemExit(
            f"[拒绝] {dest} 已存在且不是指向 .agents/skills 的链接；"
            "请先手工确认并移除旧副本，或改用 --mode copy"
        )
    dest.parent.mkdir(parents=True, exist_ok=True)
    rel_target = os.path.relpath(CANONICAL, dest.parent)
    try:
        os.symlink(rel_target, dest, target_is_directory=True)
    except OSError as exc:
        # 某些 Windows 文件系统过滤驱动会在成功创建链接后抛出 WinError 6；
        # 先回读确认，避免误落进 mklink 分支撞上「已存在」。
        if not (dest.is_symlink() and points_to_canonical(dest)):
            if os.name != "nt":
                raise SystemExit(f"[失败] 创建符号链接失败：{exc}；可改用 --mode copy") from exc
            result = subprocess.run(
                ["cmd", "/c", "mklink", "/J", str(dest), str(CANONICAL)],
                capture_output=True,
                text=True,
            )
            if result.returncode != 0:
                raise SystemExit(
                    f"[失败] 符号链接与目录联接均不可用：{result.stderr.strip()}；可改用 --mode copy"
                )
            return [f"  link {display_path(dest)} -> .agents/skills（目录联接）"]
    return [f"  link {display_path(dest)} -> {rel_target}"]


def check_host(dest: Path) -> list[str] | None:
    """返回漂移项；目录尚未生成时返回 None（可选适配，不算失败）。"""
    if not dest.exists() and not dest.is_symlink():
        return None
    if dest.exists() and points_to_canonical(dest):
        return []
    if dest.is_symlink() and not dest.exists():
        return [f"[失效] {display_path(dest)} 是指向不存在目标的链接"]
    problems: list[str] = []
    for src_skill in skill_dirs(CANONICAL):
        target = dest / src_skill.name
        if not same_tree(src_skill, target):
            problems.append(f"[漂移] {display_path(target)} 与真相源不一致")
    return problems


def resolve_dest(raw: str) -> Path:
    path = Path(raw).expanduser()
    if not path.is_absolute():
        path = REPO / path
    # 不用 Path.resolve()：它会跟随已有的符号链接，把适配路径误解析成真相源。
    return Path(os.path.abspath(str(path)))


def main() -> int:
    if not CANONICAL.is_dir():
        print(f"[错误] 缺少真相源目录：{CANONICAL}", file=sys.stderr)
        return 1

    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--host",
        action="append",
        choices=[*HOST_DIRS, *NATIVE_HOSTS, "all"],
        help="宿主适配目标；all = claude + trae + workbuddy（codex 原生读取，仅自检）",
    )
    parser.add_argument(
        "--dest",
        action="append",
        default=[],
        help="自定义宿主技能目录（相对仓库根或绝对路径），可重复",
    )
    parser.add_argument(
        "--mode",
        choices=["copy", "link"],
        default="copy",
        help="copy=覆盖写入适配副本（默认，跨平台）；link=目录链接（失败时回退提示）",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="只校验已生成适配是否与真相源一致，不写入",
    )
    args = parser.parse_args()

    hosts = args.host or []
    if "all" in hosts:
        hosts = [*HOST_DIRS, *NATIVE_HOSTS]
    targets = [(h, HOST_DIRS[h]) for h in hosts if h in HOST_DIRS]
    targets += [(str(resolve_dest(raw)), resolve_dest(raw)) for raw in args.dest]
    native = [h for h in hosts if h in NATIVE_HOSTS]

    if not targets and not native:
        parser.error("至少指定 --host 或 --dest")

    for host in native:
        print(f"[ok] {host}: {NATIVE_HOSTS[host]}")

    problems: list[str] = []
    for label, dest in targets:
        rel_label = display_path(dest)
        if args.check:
            found = check_host(dest)
            if found is None:
                print(f"[check] {label} ({rel_label}) 未生成（可选适配，跳过）")
            elif found:
                problems.extend(found)
                print(f"[check] {label} ({rel_label}) 有漂移")
            else:
                print(f"[check] {label} ({rel_label}) 一致")
            continue
        print(f"[sync] {label} ({rel_label}) mode={args.mode}")
        notes = copy_host(dest) if args.mode == "copy" else link_host(dest)
        for note in notes:
            print(note)

    if problems:
        print(
            "\n请重新运行 `python3 scripts/sync_agent_skills.py --host all` 更新适配副本。",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())