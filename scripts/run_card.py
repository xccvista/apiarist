#!/usr/bin/env python3
"""把 docs/design/ui-gap-analysis-and-todo.md 的执行卡喂给本地模型跑。

本地模型（默认 qwen3.8-27b @ localhost:8000）没有工具调用能力，所以「读代码」这一
步由本脚本代做：按卡片 `read` 里给出的锚点，从仓库里切出真实行区间（带行号）
塞进提示词，再让它只回 SEARCH/REPLACE 块。

用法：
  python3 scripts/run_card.py --list
  python3 scripts/run_card.py --card C2 --dry-run      # 只看提示词
  python3 scripts/run_card.py --card C2                # 跑、贴补丁、编译、测试
  python3 scripts/run_card.py --card C2 --no-revert    # 失败也不回滚（人工看现场）

铁律：SEARCH 必须逐字命中且唯一，否则整卡作废（不猜、不模糊匹配）。
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CARD_DIR = ROOT / "scripts" / "cards"
OUT = ROOT / "target" / "cards"
API = os.environ.get("APIARIST_CARD_API", "http://localhost:8000/v1/chat/completions")
MODEL = os.environ.get("APIARIST_CARD_MODEL", "qwen3.8-27b")
MAX_TOKENS = 32768
RUST_RULES = ROOT / ".agents/skills/rust-best-practices/references/card.md"


# ---------------------------------------------------------------- repo 读取

def read_window(path: str, anchor: str, before: int, after: int) -> str:
    """按锚点切出带行号的源码窗口；锚点必须恰好命中一次。"""
    text = (ROOT / path).read_text(encoding="utf-8")
    lines = text.splitlines()
    hits = [i for i, ln in enumerate(lines) if anchor in ln]
    if len(hits) != 1:
        raise SystemExit(f"[锚点失效] {path} 里 `{anchor}` 命中 {len(hits)} 次（要求 1 次）")
    i = hits[0]
    lo = max(0, i - before)
    hi = min(len(lines), i + after + 1)
    return "\n".join(f"{n + 1:6d}| {lines[n]}" for n in range(lo, hi)), lo + 1, hi


def grep_count(path: str, needle: str) -> int:
    f = ROOT / path
    if not f.exists():
        return 0
    return f.read_text(encoding="utf-8").count(needle)


# ---------------------------------------------------------------- 跑前快照与回滚
#
# 回滚**不能**用 `git checkout --`：本仓工作区常年是脏的（一波多处改动、按纪律不
# commit），checkout 会把这两个文件里**尚未提交的既有改动**一起抹掉。
# 2026-12-04 W10/J36 首轮就这样丢了 `src/palette.rs` 与 `ui/app/palette.rs` 里
# W7–W9 的未提交改动（CheckAllModels / SpecPicker / pick_slash / slash_move /
# 「关于 apiarist」条目），只能靠编排者凭会话里读过的全文逐字恢复。
# 改为跑卡前把待改文件抄一份到 target/cards/backup/，失败时按快照还原。


def backup(paths: list[str]) -> dict[str, bytes | None]:
    """抄下 `paths` 的当前内容，返回 {相对路径: 字节内容}；跑卡前不存在的记 None。"""
    bak = OUT / "backup"
    snap: dict[str, bytes | None] = {}
    for rel in dict.fromkeys(paths):
        f = ROOT / rel
        if f.exists():
            data = f.read_bytes()
            dst = bak / rel.replace("/", "__")
            dst.parent.mkdir(parents=True, exist_ok=True)
            dst.write_bytes(data)
            snap[rel] = data
        else:
            snap[rel] = None
    return snap


def restore(snap: dict[str, bytes | None]) -> None:
    """按快照还原；跑卡前不存在的文件（新建文件卡）直接删掉。"""
    for rel, data in snap.items():
        f = ROOT / rel
        if data is None:
            if f.exists():
                f.unlink()
                print(f"  · 已删除新建文件 {rel}")
        else:
            f.write_bytes(data)
            print(f"  · 已按快照还原 {rel}")


def load_cards() -> list[dict]:
    """cards/ 下所有 *.json 合并，按文件名排序（eseries → fseries → gseries…）。"""
    cards: list[dict] = []
    for f in sorted(CARD_DIR.glob("*.json")):
        cards += json.loads(f.read_text(encoding="utf-8"))["cards"]
    return cards


# ---------------------------------------------------------------- 提示词

SYSTEM = """你是 Rust / GPUI 桌面应用 apiarist 的程序员。你只做一张任务卡，输出必须是可直接应用的补丁块。

## 输出格式（唯一合法格式，不加任何寒暄、不写计划、不解释）

[block 1] 相对路径
SEARCH:
<逐字原文>
REPLACE:
<逐字新文>

[block 2] 相对路径
SEARCH:
...

## 硬性规则
1. SEARCH 是从源码里**逐字复制**的一段连续多行（含缩进、逗号、分号），不是摘要，不带行号。
2. SEARCH 必须在目标文件里唯一命中。若片段太短会命中多次，就把上下文多复制几行。
3. REPLACE 里**没有提到的行必须原样保留**，缩进风格保持 4 空格。
4. 只改任务卡点名的位置。禁止顺手重构、禁止重排 use、禁止改格式、禁止新增依赖。
5. 生产代码禁止 unwrap()/expect()/panic!()。
6. 颜色只能用既有常量：ACCENT BORDER PANEL TEXT MUTED WARN OK DANGER BG USER_BUBBLE。
7. 这个 gpui 版本**没有** max_h()/inset_0()/relative()；浮层用 .absolute().top_0().left_0().size_full()，
   半透明用 rgba(0xRRGGBBAA)，rgba 已在作用域内（use gpui_kit::*）。
8. 如果你判断这张卡与现有代码冲突、或锚点不存在，只输出一行：
   [BLOCKED] <原因>
9. **名字只能抄，不能造**：字段名、参数名、函数名一律从任务卡或给的源码窗口里逐字复制。
   本仓库出过的事故：把 `slash_candidates` 写成 `slash_items`、把请求参数 `rootDir` 写成 `workingDir`、
   把 `u32`/`Option<i64>` 简化成 `String` —— 这三类都会浪费一整轮。
10. **请求参数要和端点读的键一致**：写 `client.call("x/y", json!({…}))` 前先确认端点里
    `params.get("…")` 读的是哪个键，不要凭语义猜。
11. **SEARCH 的缩进逐字复制**（数行首空格）。锚定一整组多行条件容易差一格，
    优先挑其中**唯一的一行**做锚点，在它前/后插入新行。
12. 改完自检：新增的字段/方法是否真的被引用（没人读的字段会 dead_code 警告）；
    新加的 `cx.intercept_keystrokes`/订阅是否登记进 `_subscriptions`（不登记会被立刻丢弃）。

## 本仓库的 GPUI 约定（写错就是编译错误，必须照抄）
- `.on_click(move |_, _, cx| { … })` —— **三个**参数（event, window, cx）。写成 `|_, cx|` 会编译失败。
- `.on_mouse_down(MouseButton::Left, move |_, _, cx| { … })` —— 同样三个参数。
- `.hover(|s| s.bg(rgb(BG)))` —— 一个参数。
- 在 `&self` 方法里改状态：`AppContext::update_entity(cx, &view_clone, |this, cx| { …; cx.notify(); });`
  其中 `view_clone` 是 `view: &Entity<Self>` 的 `.clone()`。
- 输入框渲染：`Input::new(&self.xxx_state).w_full()`。
- 取输入值：`self.xxx_state.read(cx).value().trim().to_string()`。
- 异步请求：`let client = self.client.clone(); cx.spawn(async move |this, cx| { let r = client.call("端点", json!({…})).await; this.update(cx, |this, cx| { … }).ignore_with_log("视图更新失败"); }).detach();`
- if/else 两支返回不同元素时必须都收成 `AnyElement`：`.into_any()`。否则 `.id(…)` 那一支是
  `Stateful<Div>`、另一支是 `Div`，类型不一致会编译失败（`if cond { a.into_any() } else { b.into_any() }`）。
- 滚动容器必须先有 id：`div().id("xxx").flex().flex_col().gap_2().h(px(300.)).overflow_y_scroll()`
  —— 没有 `.id(…)` 时 `overflow_y_scroll()` 不存在（会编译失败）。
"""

FEWSHOT = """## 示例（只示范格式，不要照抄内容）

[block 1] crates/apiarist-view/src/shell.rs
SEARCH:
        .child(project_pill(project))
        .child(div().flex_1().min_w(px(0.)))
REPLACE:
        .child(project_pill(project, on_project))
        .child(div().flex_1().min_w(px(0.)))
"""


def build_prompt(card: dict) -> str:
    rules = RUST_RULES.read_text(encoding="utf-8").strip()
    if not rules:
        raise ValueError("缺少 Rust 派卡规则")
    parts = [rules, "", f"# 任务卡 {card['id']}：{card['title']}", "", "## 目标", card["goal"], ""]
    if card.get("facts"):
        parts += ["## 已核实的事实（不要怀疑、也不要重新设计）", *[f"- {f}" for f in card["facts"]], ""]
    parts += ["## 要改的位置", card["where"], ""]
    if card.get("blocks_hint"):
        parts += ["## 期望的编辑块", *[f"{i + 1}. {h}" for i, h in enumerate(card["blocks_hint"])], ""]
    if card.get("forbid"):
        parts += ["## 禁止", *[f"- {f}" for f in card["forbid"]], ""]
    if card.get("must_contain"):
        parts += ["## 改完必须能 grep 到", *[f"- {m}" for m in card["must_contain"]], ""]
    parts += [f"## 输出上限：最多 {card.get('max_blocks', 3)} 个编辑块。", ""]
    parts += ["## 相关源码（行号仅供定位，SEARCH 里不要写行号）", ""]
    for rd in card["read"]:
        snippet, lo, hi = read_window(rd["path"], rd["anchor"], rd.get("before", 40), rd.get("after", 60))
        parts += [f"### {rd['path']} 第 {lo}-{hi} 行", "```rust", snippet, "```", ""]
    return "\n".join(parts)


# ---------------------------------------------------------------- 调用模型

def call_model(prompt: str) -> str:
    if os.environ.get("APIARIST_CARD_MAX_TOKENS", str(MAX_TOKENS)) != str(MAX_TOKENS):
        raise ValueError("AGENTS.md 要求单轮输出预算为 32768")
    body = json.dumps(
        {
            "model": MODEL,
            "messages": [
                {"role": "system", "content": SYSTEM},
                {"role": "user", "content": prompt + "\n" + FEWSHOT},
            ],
            "temperature": 0.2,
            "max_tokens": MAX_TOKENS,
            "stream": False,
            # radiance 是 reasoning 模型：思考预算拉到最大（保守取输出上限的一半）
            "reasoning_effort": "high",
        },
        ensure_ascii=False,
    ).encode("utf-8")
    req = urllib.request.Request(API, data=body, headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=1800) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    msg = data["choices"][0]["message"]
    return (msg.get("content") or "").strip()


# ---------------------------------------------------------------- 解析与贴补丁

BLOCK_RE = re.compile(r"^\s*\[?block\s+(\d+)\]?\s*[:：]?\s*(\S*)\s*$", re.IGNORECASE | re.MULTILINE)


def strip_fence(text: str) -> str:
    t = text.strip("\n")
    m = re.match(r"^\s*```[a-zA-Z]*\n(.*?)\n```\s*$", t, re.DOTALL)
    return m.group(1) if m else t


def parse_blocks(raw: str) -> list[dict]:
    marks = list(BLOCK_RE.finditer(raw))
    blocks = []
    for i, m in enumerate(marks):
        end = marks[i + 1].start() if i + 1 < len(marks) else len(raw)
        chunk = raw[m.end():end]
        sm = re.search(r"^\s*SEARCH\s*[:：]\s*$", chunk, re.MULTILINE)
        rm = re.search(r"^\s*REPLACE\s*[:：]\s*$", chunk, re.MULTILINE)
        if not (sm and rm):
            continue
        search = strip_fence(chunk[sm.end():rm.start()])
        replace = strip_fence(chunk[rm.end():])
        blocks.append({"no": int(m.group(1)), "path": m.group(2).strip(), "search": search, "replace": replace})
    return blocks


def apply_blocks(blocks: list[dict], allow: list[str], default_path: str) -> list[str]:
    touched = []
    for b in blocks:
        path = b["path"] or default_path
        path = path.strip("`'\" ")
        if path not in allow:
            raise SystemExit(f"[拒绝] 块 {b['no']} 指向未授权文件：{path}（允许：{allow}）")
        if not b["search"].strip():
            raise SystemExit(f"[拒绝] 块 {b['no']} 的 SEARCH 为空")
        f = ROOT / path
        new_markers = {"(new file)", "new file", "<new file>", "新建文件"}
        if b["search"].strip().lower() in new_markers:
            if f.exists():
                raise SystemExit(f"[拒绝] 块 {b['no']} 要新建 {path}，但文件已存在")
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_text(b["replace"] + "\n", encoding="utf-8")
            touched.append(path)
            print(f"  · block {b['no']} 已新建 {path}")
            continue
        text = f.read_text(encoding="utf-8")
        n = text.count(b["search"])
        if n != 1:
            raise SystemExit(f"[锚点失效] 块 {b['no']} 在 {path} 命中 {n} 次（要求 1 次）")
        f.write_text(text.replace(b["search"], b["replace"], 1), encoding="utf-8")
        touched.append(path)
        print(f"  · block {b['no']} 已应用到 {path}")
    return touched


# ---------------------------------------------------------------- 校验

def cargo(args: list[str]) -> tuple[int, str]:
    p = subprocess.run(["cargo", *args], cwd=ROOT, capture_output=True, text=True)
    out = (p.stdout or "") + (p.stderr or "")
    return p.returncode, out


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--card")
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--no-revert", action="store_true")
    args = ap.parse_args()

    cards = load_cards()
    if args.list:
        for c in cards:
            print(f"{c['id']:<4} {c['crate']:<11} {c['title']}")
        return 0

    card = next((c for c in cards if c["id"] == args.card), None)
    if not card:
        raise SystemExit(f"没有这张卡：{args.card}")

    prompt = build_prompt(card)
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / f"{card['id']}.prompt.md").write_text(prompt, encoding="utf-8")
    print(f"[{card['id']}] 提示词 {len(prompt)} 字符 → {OUT / (card['id'] + '.prompt.md')}")
    if args.dry_run:
        print(prompt)
        return 0

    # 事前核锚点：卡片声明的锚点必须先存在，否则不要浪费一次推理
    scope = list(dict.fromkeys(card["files_allow"] + [r["path"] for r in card.get("read", [])]))
    for a in card.get("anchors", []):
        total = sum(grep_count(p, a) for p in scope)
        if total != 1:
            raise SystemExit(f"[锚点失效] `{a}` 在 {scope} 里命中 {total} 次（要求 1 次）")

    raw = call_model(prompt)
    (OUT / f"{card['id']}.raw.md").write_text(raw, encoding="utf-8")
    print(f"[{card['id']}] 模型回包 {len(raw)} 字符 → {OUT / (card['id'] + '.raw.md')}")

    if card.get("mode") == "analysis":
        print(raw)
        return 0

    if "[BLOCKED]" in raw:
        print(raw)
        return 2

    blocks = parse_blocks(raw)
    if not blocks:
        print("[失败] 模型没有输出任何可解析的编辑块。原始回包：\n")
        print(raw[:4000])
        return 3
    print(f"[{card['id']}] 解析到 {len(blocks)} 个编辑块")

    snap = backup(card["files_allow"])
    touched = apply_blocks(blocks, card["files_allow"], card["files_allow"][0])

    code, out = cargo(["check", "-p", card["crate"]])
    if code != 0:
        print(out[-4000:])
        if not args.no_revert:
            restore(snap)
            print(f"[失败] cargo check 不过，已按快照回滚 {sorted(snap)}")
        return 4

    code, out = cargo(["test", "-p", card["crate"]])
    if code != 0:
        print(out[-4000:])
        if not args.no_revert:
            restore(snap)
            print(f"[失败] cargo test 不过，已按快照回滚 {sorted(snap)}")
        return 5
    tail = [ln for ln in out.splitlines() if "test result" in ln]
    print("  " + " / ".join(tail))

    missing = [m for m in card.get("must_contain", []) if not any(grep_count(p, m) for p in card["files_allow"])]
    if missing:
        print(f"[警告] 以下内容没 grep 到：{missing}")
        return 6

    print(f"[通过] {card['id']} 已应用并编译测试通过；改动文件：{sorted(set(touched))}")
    print(subprocess.run(["git", "diff", "--stat"], cwd=ROOT, capture_output=True, text=True).stdout)
    return 0


if __name__ == "__main__":
    sys.exit(main())
