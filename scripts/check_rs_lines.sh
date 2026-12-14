#!/usr/bin/env bash
# 单文件行数门禁：crates/**/*.rs 必须 < 300 行。
#
# 例外机制：白名单里的文件允许超限，但必须同时在本脚本内写明理由，
# 并在 docs/design/refactor-tasks-for-local-model.md 的「行数门禁豁免」一节登记。
# 白名单只接受「高内聚、拆分等于逻辑重构」的文件，不接受「懒得拆」。
set -uo pipefail
cd "$(dirname "$0")/.."

# ---- 白名单（每行一个，相对仓库根路径）--------------------------------------
# 当前为空：T3.14 把 prompt.rs 的 run_prompt 按阶段拆到 prompt_round.rs 之后，
# 全仓已无超长文件。新增条目必须同时写理由并登记到
# docs/design/refactor-tasks-for-local-model.md 的「行数门禁豁免登记」表。
allow_paths=""

# ---- 对应的豁免理由（改动白名单必须同步改这里）------------------------------
allow_reason=""

report="$(mktemp)"
exempt="$(mktemp)"
raw="$(mktemp)"
trap 'rm -f "$report" "$exempt" "$raw"' EXIT

find crates -name '*.rs' -type f -print0 | xargs -0 wc -l > "$raw"
awk -v allow="$allow_paths" -v rej="$report" -v ex="$exempt" '
  BEGIN {
    n = split(allow, a, "\n")
    for (i = 1; i <= n; i++) if (a[i] != "") ok[a[i]] = 1
  }
  $1 >= 300 && $2 != "total" {
    if ($2 in ok) printf "%6d  %s\n", $1, $2 > ex
    else          printf "%6d  %s\n", $1, $2 > rej
  }
' "$raw"

if [ -s "$report" ]; then
  echo "以下文件达到或超过 300 行（未登记豁免）：" >&2
  cat "$report" >&2
  exit 1
fi

if [ -s "$exempt" ]; then
  echo "PASS: 超 300 行的文件全部在豁免白名单内（见下）"
  echo "豁免（超 300 行但已登记理由）："
  cat "$exempt"
  echo "  理由："
  echo "$allow_reason"
else
  echo "PASS: 所有 crates/**/*.rs 均 < 300 行，无豁免"
fi
exit 0
