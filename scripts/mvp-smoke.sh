#!/usr/bin/env bash
# 最小可用版本（MVP）端到端冒烟。
#
# 只验证「一个真实用户从零走一遍」的那条路，不追求覆盖需求条目：
#   内核启动 → 模型可用 → 建项目 → 建会话 → 真对话 → 工具写入 → 资产可见 → 审计有痕 → 重启后可续聊
#
# 用法：
#   bash scripts/mvp-smoke.sh                 # 用仓库 apiarist.toml 的内网端点
#   BASE_URL=... MODEL=... bash scripts/mvp-smoke.sh
#   KEEP=1 bash scripts/mvp-smoke.sh          # 保留数据目录，便于事后查库
#
# 退出码 = 失败步骤数，0 表示全通。

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APIARIST="$ROOT/target/debug/apiarist"
WORK="${APIARIST_DATA_DIR:-$ROOT/tmp/mvp-smoke}"
# 项目目录必须放在数据目录之外，否则内核会以「禁止绑定数据目录」拒绝。
PROJ="${APIARIST_PROJECT_DIR:-$ROOT/tmp/mvp-project}"

if [[ ! -x "$APIARIST" ]]; then
  echo "缺少 $APIARIST，先 cargo build" >&2
  exit 1
fi

if [[ -z "${KEEP:-}" ]]; then
  rm -rf "$WORK" "$PROJ"
fi
mkdir -p "$WORK" "$PROJ"
export APIARIST_DATA_DIR="$WORK"

PASS=0
FAIL=0
step() { printf '\n\033[1m== %s ==\033[0m\n' "$*"; }
ok()   { printf '  \033[32mPASS\033[0m %s\n' "$*"; PASS=$((PASS + 1)); }
bad()  { printf '  \033[31mFAIL\033[0m %s\n' "$*"; FAIL=$((FAIL + 1)); }
check() { if eval "$2" >/dev/null 2>&1; then ok "$1"; else bad "$1"; fi; }

SERVE_PID=""
stop_kernel() {
  if [[ -n "$SERVE_PID" ]] && kill -0 "$SERVE_PID" 2>/dev/null; then
    kill "$SERVE_PID" 2>/dev/null
    for _ in $(seq 1 50); do
      kill -0 "$SERVE_PID" 2>/dev/null || break
      sleep 0.1
    done
  fi
}
trap stop_kernel EXIT

wait_endpoint() {
  for _ in $(seq 1 100); do
    [[ -f "$APIARIST_DATA_DIR/endpoint.json" ]] && return 0
    sleep 0.1
  done
  return 1
}

# ---------------------------------------------------------------- S0 内核
step "S0 内核启动"
"$APIARIST" serve >"$WORK/serve.log" 2>&1 &
SERVE_PID=$!
if wait_endpoint; then
  ok "内核就绪（pid=$SERVE_PID，endpoint.json 已写出）"
else
  bad "内核 10s 内未写出 endpoint.json"
  tail -30 "$WORK/serve.log"
  exit 1
fi

# ---------------------------------------------------------------- S1 模型
step "S1 模型端点"
if "$APIARIST" model check >"$WORK/model-check.log" 2>&1; then
  ok "model check 通过"
else
  bad "model check 失败（没有可用模型，后续对话必然失败）"
  cat "$WORK/model-check.log"
fi

# ---------------------------------------------------------------- S2 项目
step "S2 建项目"
PID_="$("$APIARIST" project new "MVP 冒烟" --root "$PROJ" 2>"$WORK/project.log" | grep -oE '[0-9a-f]{8}-[0-9a-f-]{27}' | head -1)"
if [[ -n "$PID_" ]]; then
  ok "项目已建：$PID_"
  "$APIARIST" project use "$PID_" >/dev/null 2>&1 && ok "已切到该项目" || bad "project use 失败"
else
  bad "project new 无输出"
  cat "$WORK/project.log"
fi

# ---------------------------------------------------------------- S3 会话
step "S3 建会话"
SID="$("$APIARIST" session new --dir "$PROJ" 2>"$WORK/session.log" | grep -oE '[0-9a-f]{8}-[0-9a-f-]{27}' | head -1)"
if [[ -n "$SID" ]]; then
  ok "会话已建：$SID（工作目录 $PROJ）"
else
  bad "session new 无输出"
  cat "$WORK/session.log"
fi

# ---------------------------------------------------------------- S4 真对话
step "S4 一轮真实对话"
if "$APIARIST" chat --session "$SID" "用一句话说明 Rust 的所有权规则，不要用工具。" \
     >"$WORK/chat1.log" 2>&1; then
  if grep -q "所有权" "$WORK/chat1.log"; then
    ok "模型有回复（含「所有权」）"
  else
    ok "模型有回复（内容未含关键词，人工确认）"
  fi
else
  bad "chat 失败"
  tail -20 "$WORK/chat1.log"
fi

# ---------------------------------------------------------------- S5 历史
step "S5 历史可读"
"$APIARIST" session show "$SID" >"$WORK/show1.log" 2>&1
check "会话里能读到刚才那轮提问" "grep -q '所有权' '$WORK/show1.log'"

# ---------------------------------------------------------------- S6 工具
step "S6 工具调用（写入需授权）"
# 终端确认读 stdin 一行：[1] 允许一次
echo "1" | timeout 180 "$APIARIST" chat --session "$SID" \
  "请在当前工作目录新建 note.txt，只写一行 ok，然后告诉我你做完了。" \
  >"$WORK/chat2.log" 2>&1
if [[ -f "$PROJ/note.txt" ]]; then
  ok "工具真的落盘：$PROJ/note.txt"
else
  bad "未产生 $PROJ/note.txt"
  tail -20 "$WORK/chat2.log"
fi

# ---------------------------------------------------------------- S7 资产
step "S7 资产账本"
"$APIARIST" asset list >"$WORK/assets.log" 2>&1
check "资产列表能看到 note.txt" "grep -q 'note.txt' '$WORK/assets.log'"

# ---------------------------------------------------------------- S8 审计
step "S8 审计留痕"
"$APIARIST" audit list --limit 50 >"$WORK/audit.log" 2>&1
check "审计里至少有 1 条记录" "grep -qE '[0-9]{4}-[0-9]{2}-[0-9]{2}|[a-z]+\\.[a-z]+' '$WORK/audit.log'"

# ---------------------------------------------------------------- S9 重启续聊
step "S9 重启内核后续聊"
stop_kernel
SERVE_PID=""
"$APIARIST" serve >"$WORK/serve2.log" 2>&1 &
SERVE_PID=$!
if wait_endpoint; then
  ok "内核重启就绪"
else
  bad "重启后无 endpoint.json"
fi
"$APIARIST" session show "$SID" >"$WORK/show2.log" 2>&1
check "重启后仍能读到旧会话历史" "grep -q '所有权' '$WORK/show2.log'"
if "$APIARIST" chat --session "$SID" "我刚才让你建了什么文件？只回答文件名。" \
     >"$WORK/chat3.log" 2>&1; then
  check "续聊时模型仍记得上下文（提到 note.txt）" "grep -q 'note.txt' '$WORK/chat3.log'"
else
  bad "重启后续聊失败"
  tail -20 "$WORK/chat3.log"
fi

# ---------------------------------------------------------------- S10 默认项目
step "S10 不建项目也能用（默认项目 + 自动工作目录）"
# 最常见的用法：装好直接开聊。默认项目没有 root_dir，边界应退回会话工作目录。
"$APIARIST" project use default >/dev/null 2>&1
SID2="$("$APIARIST" session new 2>"$WORK/session2.log" | grep -oE '[0-9a-f]{8}-[0-9a-f-]{27}' | head -1)"
if [[ -n "$SID2" ]]; then
  ok "默认项目下会话已建：$SID2"
  echo "1" | timeout 180 "$APIARIST" chat --session "$SID2" \
    "请在工作目录新建 c.txt，内容写 ok，只做这一件事。" >"$WORK/chat4.log" 2>&1
  "$APIARIST" asset list >"$WORK/assets2.log" 2>&1
  check "默认项目下写出的文件也进资产账本" "grep -q 'c.txt' '$WORK/assets2.log'"
else
  bad "默认项目下 session new 失败"
  cat "$WORK/session2.log"
fi

# ---------------------------------------------------------------- 汇总
step "汇总"
printf '  通过 %d 项，失败 %d 项\n' "$PASS" "$FAIL"
printf '  数据目录：%s\n' "$WORK"
[[ "$FAIL" -eq 0 ]] && printf '\033[32m  MVP 链路全通\033[0m\n'
exit "$FAIL"
