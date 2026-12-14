#!/usr/bin/env python3
"""用本地模型（OpenAI 兼容接口）对某个 commit 批次做 Rust 最佳实践 review。

输入不是原始 diff（太大且会被截断），而是结构化审查包：
- 变更文件与行数
- 新增文件的公共 API 表面（pub / pub(crate) 签名）
- 删除文件的顶层项清单（用于核对有无丢失）
- 测试数量对比
- 行数门禁输出

用法:
    python3 scripts/local_review.py <base_ref> [<target_ref>]
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import urllib.request
from pathlib import Path

ENDPOINT = "http://localhost:8000/v1/chat/completions"
# 角色分工（README「模型角色分工」）：review/反审属通用角色，默认 qwen4-35b-a3b-iq8r，
# 与代码执行器 qwen3.8-27b 错开，避免执行者自审；需要换模型时用 APIARIST_REVIEW_MODEL 覆盖。
MODEL = os.environ.get("APIARIST_REVIEW_MODEL", "qwen4-35b-a3b-iq8r")
MAX_API_CHARS = 20000

SYSTEM = """你是资深 Rust 代码审查者。只能基于给定材料判断，不要臆测未提供的代码。

审查清单（按严重度输出）：
1. 行为一致性：被删除文件的顶层项是否都能在新增模块中找到；测试数量是否与基线一致。
2. 可见性：pub / pub(crate) / pub(super) / 私有是否最小必要；有无把实现细节暴露到 crate 外。
3. 模块边界：是否有 glob 重导出失控（pub use xxx::*）、同名符号歧义风险、循环依赖。
4. 生产级规范：生产路径新增 unwrap/expect/panic、unsafe、错误类型是否结构化。
5. 拆分质量：单文件是否仍 >300 行、单函数是否 >250 行、有无复制粘贴造成的重复逻辑。

输出格式（中文，简洁）：
- 结论：通过 / 有风险 / 阻断
- 问题列表：每条给 [严重度] 文件 问题 → 建议
- 若材料不足以判定某条，写「材料不足」，不要编造
不要输出客套话。"""


def sh(cmd: list[str]) -> str:
    return subprocess.run(cmd, capture_output=True, text=True, check=False).stdout


def top_items(text: str) -> list[str]:
    out = []
    for line in text.splitlines():
        s = line.strip()
        if re.match(
            r"^(pub(\([^)]*\))?\s+)?(async\s+)?(fn|struct|enum|trait|const|static|type|mod|impl)\b",
            s,
        ):
            out.append(s[:120])
    return out


def wc(path: Path) -> int:
    try:
        return len(path.read_text(errors="replace").splitlines())
    except OSError:
        return 0


def main() -> int:
    base = sys.argv[1] if len(sys.argv) > 1 else "HEAD~1"
    target = sys.argv[2] if len(sys.argv) > 2 else "HEAD"

    name_status = sh(["git", "diff", "--name-status", f"{base}..{target}"])
    stat = sh(["git", "diff", "--stat", f"{base}..{target}"])

    added, deleted, modified = [], [], []
    for line in name_status.splitlines():
        parts = line.split("\t")
        if len(parts) < 2:
            continue
        status, path = parts[0], parts[-1]
        if not path.endswith(".rs"):
            continue
        if status.startswith("A"):
            added.append(path)
        elif status.startswith("D"):
            deleted.append(path)
        elif status.startswith("M"):
            modified.append(path)

    api_lines: list[str] = []
    for p in added:
        f = Path(p)
        api_lines.append(f"\n### {p} ({wc(f)} 行)")
        for item in top_items(f.read_text(errors="replace")):
            api_lines.append(f"  {item}")

    api_text = "\n".join(api_lines)
    if len(api_text) > MAX_API_CHARS:
        api_text = api_text[:MAX_API_CHARS] + "\n[公共项已截断]"

    gone: list[str] = []
    for p in deleted:
        old = sh(["git", "show", f"{base}:{p}"])
        gone.append(f"\n### {p}（已删除，共 {len(old.splitlines())} 行）")
        for item in top_items(old):
            gone.append(f"  {item}")
    gone_text = "\n".join(gone)

    # 测试数量对比
    def count_tests(ref: str) -> int:
        out = sh(["git", "grep", "-c", "#[test]", ref, "--", "crates/*/src/*.rs"])
        total = 0
        for line in out.splitlines():
            if ":" in line:
                try:
                    total += int(line.rsplit(":", 1)[1])
                except ValueError:
                    pass
        return total

    tests_before = count_tests(base)
    tests_after = count_tests(target)

    gate = sh(["bash", "scripts/check_rs_lines.sh"])

    prompt = f"""批次: {base}..{target}

## diff --stat
{stat}

## 新增/迁入文件与公共项
{api_text or "(无)"}

## 被删除文件与原有顶层项
{gone_text or "(无)"}

## 测试数量（#[test] 计数）
- 变更前: {tests_before}
- 变更后: {tests_after}

## 行数门禁输出
{gate.strip() or "(无输出，全部达标)"}
"""
    body = json.dumps(
        {
            "model": MODEL,
            "messages": [
                {"role": "system", "content": SYSTEM},
                {"role": "user", "content": prompt},
            ],
            "max_tokens": 3000,
            "temperature": 0.1,
        }
    ).encode()

    req = urllib.request.Request(
        ENDPOINT, data=body, headers={"Content-Type": "application/json"}
    )
    with urllib.request.urlopen(req, timeout=600) as resp:
        data = json.load(resp)

    msg = data["choices"][0]["message"]
    content = (msg.get("content") or "").strip()
    if not content:
        content = (msg.get("reasoning_content") or "").strip()
        print("[模型只产出 reasoning，以下为其内容]\n")
    print(content)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
