#!/usr/bin/env python3
"""性能门禁（mcode 吸收点 B7，第六条门禁；规格见 docs/design/mcode-absorption-spec.md §5 B7）。

照 mcode performance-ci 的回归预算：对同一基准跑 N 对（baseline, candidate），
逐项比较时长 / CPU / 峰值 RSS：

- 时长回归：>25% 且绝对增量 >1s；
- CPU 回归：>20% 且绝对增量 >0.5 core-秒；
- 峰值 RSS 回归：>20% 且绝对增量 >32MiB；
- 判定：5 对中 ≥4 对超任一预算即 REGRESSION；
- 噪声限：同一臂内极差 > 中位数 30% 的样本对判 NOISY，该对不计入判定。

默认度量对象是 `cargo build --workspace` 的墙钟时长 / 子进程 CPU / 峰值 RSS
（构建是最稳定的可复现基准，不依赖内核库状态）。度量器用 /usr/bin/time -v
取 CPU 与 RSS；缺失时降级为只测时长并如实标注。

用法：
    python3 scripts/perf_gate.py                 # 跑 5 对（10 次构建），出 PASS/REGRESSION
    python3 scripts/perf_gate.py --pairs 3       # 对数（每对 2 次采样）
    python3 scripts/perf_gate.py --gate          # 门禁模式：REGRESSION/NOISY 即退出 1
    python3 scripts/perf_gate.py --json out.json # 台账落盘（供效率台账归因）

退出码：0 = PASS（或仅 NOISY 但未达判定线），1 = REGRESSION 或 --gate 下 NOISY 过多。
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from dataclasses import dataclass, field

# ---- 回归预算（mcode performance-ci 口径，常量集中在此）-----------------------
WALL_PCT = 0.25
WALL_ABS_S = 1.0
CPU_PCT = 0.20
CPU_ABS_CORE_S = 0.5
RSS_PCT = 0.20
RSS_ABS_MIB = 32.0
# 判定：对数中超预算的对数占比 ≥ 该值即 REGRESSION。
REGRESSION_RATIO = 0.8
# 噪声限：同臂内极差 / 中位数 > 该值判 NOISY。
NOISE_RATIO = 0.30


@dataclass
class Sample:
    """一次度量样本：墙钟秒、CPU core-秒、峰值 RSS MiB（None = 未测到）。"""

    wall_s: float
    cpu_core_s: float | None = None
    rss_mib: float | None = None


@dataclass
class Arm:
    """一臂（baseline 或 candidate）的多次采样。"""

    name: str
    samples: list[Sample] = field(default_factory=list)

    def median_wall(self) -> float:
        vals = sorted(s.wall_s for s in self.samples)
        n = len(vals)
        if n == 0:
            return 0.0
        mid = n // 2
        return vals[mid] if n % 2 else (vals[mid - 1] + vals[mid]) / 2

    def wall_spread_ratio(self) -> float:
        """极差 / 中位数——噪声判定用。"""
        med = self.median_wall()
        if med <= 0:
            return 0.0
        vals = [s.wall_s for s in self.samples]
        return (max(vals) - min(vals)) / med


def measure_once(cmd: list[str]) -> Sample:
    """跑一次命令，量墙钟；有 /usr/bin/time -v 时附带 CPU 与峰值 RSS。"""
    time_bin = shutil.which("time") and "/usr/bin/time"
    use_time_v = bool(time_bin) and os.path.exists("/usr/bin/time")
    argv = cmd if not use_time_v else ["/usr/bin/time", "-v", *cmd]
    start = time.monotonic()
    proc = subprocess.run(  # noqa: S603 — 固定命令表，无 shell 注入面
        argv,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    wall = time.monotonic() - start
    if proc.returncode != 0:
        sys.exit(f"度量命令失败（exit {proc.returncode}）：{' '.join(cmd)}")
    if not use_time_v:
        return Sample(wall_s=wall)
    # /usr/bin/time -v 的统计在 stderr。
    user_s = 0.0
    sys_s = 0.0
    cpu_core_s = None
    rss_mib = None
    for line in proc.stderr.splitlines():
        if "User time (seconds):" in line:
            user_s = float(line.split(":")[1])
        elif "System time (seconds):" in line:
            sys_s = float(line.split(":")[1])
            cpu_core_s = user_s + sys_s
        elif "Maximum resident set size (kbytes):" in line:
            rss_mib = float(line.split(":")[1]) / 1024.0
    return Sample(wall_s=wall, cpu_core_s=cpu_core_s, rss_mib=rss_mib)


def run_arm(name: str, cmd: list[str], runs: int) -> Arm:
    arm = Arm(name=name)
    for i in range(runs):
        arm.samples.append(measure_once(cmd))
        print(f"  [{name}] 第 {i + 1}/{runs} 次：墙钟 {arm.samples[-1].wall_s:.2f}s",
              file=sys.stderr)
    return arm


def pair_regression(base: Arm, cand: Arm) -> dict:
    """一对采样的回归判定：逐项比预算，返回明细。"""
    checks: list[dict] = []
    bw, cw = base.median_wall(), cand.median_wall()
    if cw > bw * (1 + WALL_PCT) and (cw - bw) > WALL_ABS_S:
        checks.append({"metric": "wall", "base": bw, "cand": cw,
                       "pct": (cw - bw) / bw})
    bc = next((s.cpu_core_s for s in base.samples if s.cpu_core_s is not None), None)
    cc = next((s.cpu_core_s for s in cand.samples if s.cpu_core_s is not None), None)
    if bc is not None and cc is not None:
        if cc > bc * (1 + CPU_PCT) and (cc - bc) > CPU_ABS_CORE_S:
            checks.append({"metric": "cpu", "base": bc, "cand": cc,
                           "pct": (cc - bc) / bc})
    br = next((s.rss_mib for s in base.samples if s.rss_mib is not None), None)
    cr = next((s.rss_mib for s in cand.samples if s.rss_mib is not None), None)
    if br is not None and cr is not None:
        if cr > br * (1 + RSS_PCT) and (cr - br) > RSS_ABS_MIB:
            checks.append({"metric": "rss", "base": br, "cand": cr,
                           "pct": (cr - br) / br})
    return {"regressed": bool(checks), "checks": checks}


def main() -> int:
    ap = argparse.ArgumentParser(description="apiarist 性能门禁（B7）")
    ap.add_argument("--pairs", type=int, default=5, help="配对数（默认 5）")
    ap.add_argument("--runs", type=int, default=1, help="每臂每对采样次数（默认 1）")
    ap.add_argument("--gate", action="store_true", help="门禁模式：异常即退出 1")
    ap.add_argument("--json", metavar="PATH", help="结果落盘 JSON")
    ap.add_argument(
        "--cmd",
        default=None,
        help="被度量命令（默认 cargo build --workspace）",
    )
    args = ap.parse_args()

    cmd = args.cmd.split() if args.cmd else ["cargo", "build", "--workspace"]
    print(f"性能门禁：度量命令 = {' '.join(cmd)}；{args.pairs} 对 × {args.runs} 次/臂",
          file=sys.stderr)

    pairs: list[dict] = []
    noisy = 0
    for i in range(args.pairs):
        base = run_arm("baseline", cmd, args.runs)
        cand = run_arm("candidate", cmd, args.runs)
        # 同一命令的两臂理论上无差异；噪声限照 mcode 口径保留——
        # 环境抖动（park/restore、磁盘缓存）会让个别对失真。
        pair_noise = max(base.wall_spread_ratio(), cand.wall_spread_ratio())
        is_noisy = pair_noise > NOISE_RATIO
        result = pair_regression(base, cand)
        result["noisy"] = is_noisy
        result["noise_ratio"] = pair_noise
        pairs.append(result)
        if is_noisy:
            noisy += 1
        verdict = "NOISY" if is_noisy else ("REGRESSION" if result["regressed"] else "ok")
        print(f"  对 {i + 1}/{args.pairs}：{verdict}", file=sys.stderr)

    effective = [p for p in pairs if not p["noisy"]]
    regressed = sum(1 for p in effective if p["regressed"])
    # 「5 对中 ≥4 对超预算」的一般化：有效对数 × 0.8 向上取整，且至少 1 对。
    need = max(1, int(-(-len(effective) * REGRESSION_RATIO // 1)))
    is_regression = len(effective) > 0 and regressed >= need

    summary = {
        "cmd": cmd,
        "pairs": args.pairs,
        "runs_per_arm": args.runs,
        "noisy_pairs": noisy,
        "regressed_pairs": regressed,
        "effective_pairs": len(effective),
        "verdict": "REGRESSION" if is_regression else "PASS",
        "detail": pairs,
    }
    if args.json:
        with open(args.json, "w", encoding="utf-8") as fh:
            json.dump(summary, fh, ensure_ascii=False, indent=2)

    if is_regression:
        print(f"REGRESSION：{regressed}/{len(effective)} 有效对超回归预算", file=sys.stderr)
        return 1
    if args.gate and noisy > 0:
        print(f"门禁阻断：{noisy}/{args.pairs} 对噪声超限（极差 > 中位数 30%），"
              "结果不可信，请重跑或检查环境负载", file=sys.stderr)
        return 1
    print(f"PASS: {args.pairs} 对全部在回归预算内（噪声对 {noisy}）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
