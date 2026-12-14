#!/usr/bin/env bash
# V0 三场景可复现脚本（Windows Git Bash）。
#
# 前提：已 cargo build；本机存在 OpenAI 兼容服务（默认示例 http://localhost:8000/v1）。
# 用法：
#   export APIARIST_DATA_DIR=D:/codes/apiarist/tmp/apiarist-v0-data
#   BASE_URL=http://localhost:8000/v1 MODEL=radiance bash scripts/run-v0-scenarios.sh
#
# 注意：会真实调用远端模型并写入状态库；换 BASE_URL / MODEL 即可对其他端点复跑。

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BASE_URL="${BASE_URL:-http://localhost:8000/v1}"
MODEL="${MODEL:-radiance}"
APIARIST="$ROOT/target/debug/apiarist.exe"

export APIARIST_DATA_DIR="${APIARIST_DATA_DIR:-$ROOT/tmp/apiarist-v0-data}"
mkdir -p "$APIARIST_DATA_DIR"

cleanup() {
  if [[ -n "${SERVE_PID:-}" ]] && kill -0 "$SERVE_PID" 2>/dev/null; then
    kill "$SERVE_PID" 2>/dev/null || true
    wait "$SERVE_PID" 2>/dev/null || true
  fi
}
trap cleanup EXIT

echo "== 步骤 0：启动内核 =="
"$APIARIST" serve > "$APIARIST_DATA_DIR/serve.log" 2>&1 &
SERVE_PID=$!
sleep 2
cat "$APIARIST_DATA_DIR/serve.log"

echo "== 步骤 1：配置模型端点 =="
"$APIARIST" model add lan --name "内网 llama.cpp" --base-url "$BASE_URL" --model "$MODEL" --default
"$APIARIST" model list
"$APIARIST" model check lan

echo "== 场景 S1：首次对话 =="
SID="$("$APIARIST" session new)"
echo "sessionId=$SID"
"$APIARIST" chat --session "$SID" "用一句话说明 Rust 的所有权规则"

echo "== 场景 S2：切换模型后继续 =="
"$APIARIST" model add lan-alt --name "内网 llama.cpp (alt)" --base-url "$BASE_URL" --model "$MODEL"
"$APIARIST" model use --session "$SID" lan-alt "$MODEL"
"$APIARIST" chat --session "$SID" "我刚才问的是什么？一句话回答"

echo "== 场景 S3：重启后续聊 =="
kill "$SERVE_PID" 2>/dev/null || true
wait "$SERVE_PID" 2>/dev/null || true
"$APIARIST" serve > "$APIARIST_DATA_DIR/serve2.log" 2>&1 &
SERVE_PID=$!
sleep 2
"$APIARIST" session list
"$APIARIST" session show "$SID"
"$APIARIST" chat --session "$SID" "第三轮：请用一句话总结我们这次聊了什么"

echo "== 状态库实读 =="
python - <<'PY'
import sqlite3
con = sqlite3.connect("tmp/apiarist-v0-data/apiarist.db")
con.row_factory = sqlite3.Row
print("schema_version =", con.execute("SELECT MAX(version) FROM schema_version").fetchone()[0])
for r in con.execute("SELECT id, name, provider_ref, model, status FROM sessions"):
    print("session:", dict(r))
for r in con.execute("SELECT id, role, substr(content,1,60) AS c FROM messages ORDER BY id"):
    print("message:", dict(r))
for r in con.execute("SELECT id, base_url, api_key_ref, models_json, is_default FROM model_endpoints"):
    print("endpoint:", dict(r))
PY

echo "完成。证据请归档到 docs/research/probes/<date>-v0/artifacts/"
