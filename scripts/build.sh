#!/usr/bin/env bash
# scripts/build.sh —— 构建 apiarist 并控制 target 体积膨胀
#
# 用法：
#   ./scripts/build.sh                # debug 构建，exe 拷到 dist/，构建后自动清增量缓存
#   ./scripts/build.sh release        # release 构建
#   ./scripts/build.sh --full-clean   # 全清 target（exe 已在 dist/，不受影响）
#
# 体积策略（cargo 默认只堆不清，多次编译后 target 会涨到数 GB）：
#   1. 最终产物（apiarist.exe / apiarist-view.exe）始终拷到 dist/ —— 之后怎么清理都不影响使用；
#   2. 构建后默认删 target/*/incremental（纯缓存，可随时重建，通常占数百 MB）；
#   3. --full-clean：cargo clean 全清（释放最大，代价是下次全量重编）。
#   4. 依赖级陈旧产物清理可装 cargo-sweep（cargo install cargo-sweep，
#      用法 cargo sweep --time 14）；不装也行，用 --full-clean 兜底。
# Windows cmd / 双击用等价的 scripts/build.bat。
set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE=debug
FULL=0
for arg in "$@"; do
  case "$arg" in
    release|--release) PROFILE=release ;;
    --full-clean)      FULL=1 ;;
    -h|--help)
      sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'
      exit 0 ;;
    *) echo "未知参数: $arg（--help 看用法）" >&2; exit 2 ;;
  esac
done

flags=()
[ "$PROFILE" = release ] && flags+=(--release)

echo "== cargo build ${flags[*]:-}（$PROFILE）=="
cargo build "${flags[@]}"

# ---- 产物外移：dist/ 与 target 解耦，之后随意清理 ----
# 产物名按平台：Windows 带 .exe（build.bat），Linux/macOS 无扩展名。
mkdir -p dist
for exe in apiarist apiarist-view; do
  found=""
  for cand in "target/$PROFILE/$exe" "target/$PROFILE/$exe.exe"; do
    if [ -f "$cand" ]; then found="$cand"; break; fi
  done
  if [ -n "$found" ]; then
    cp -f "$found" "dist/$exe"
  else
    echo "警告: 未找到 target/$PROFILE/$exe（或 $exe.exe）" >&2
  fi
done
echo "== dist/ =="
ls -la dist/

du_size() { du -sh "$1" 2>/dev/null | cut -f1; }

echo "== 清理 =="
if [ "$FULL" = 1 ]; then
  echo "全清 target/（exe 已保存在 dist/）..."
  cargo clean
else
  before=$(du_size target)
  rm -rf target/debug/incremental target/release/incremental
  echo "已清增量缓存: $before -> $(du_size target)"
fi

echo "== 完成 =="
echo "target 总体积: ${target:-}$(du_size target 2>/dev/null || echo '（已清空）')"
echo "可执行文件:    dist/apiarist / dist/apiarist-view（Windows 为 dist/apiarist.exe / dist/apiarist-view.exe）"
