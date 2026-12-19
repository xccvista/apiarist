#!/usr/bin/env bash
# scripts/package.sh —— 组装 Linux 便携（portal）发布包（ADR 0023）
#
# 用法：
#   ./scripts/package.sh              # release 构建 + 组装 tar.gz
#   ./scripts/package.sh --skip-build # 复用已有 target/release 产物，只重新组装
#
# 产物：dist/apiarist-<版本>-linux-<arch>.tar.gz + 同名 .sha256
# 包内布局（ADR 0023 §2）：
#   apiarist / apiarist-view / APIARIST_PORTABLE（空标记）/ apiarist.toml（脱敏模板）
#   VERSION / LICENSE / NOTICE.txt / data/（空目录，运行时由 ensure_data_dir 落内容）
#
# 红线：apiarist.toml 一律用内联脱敏模板生成，绝不拷贝仓库根的真实配置
# （可能含明文密钥）；包内绝不含运行态产物（apiarist.db / endpoint.json / kernel.pid / logs）。
set -euo pipefail
cd "$(dirname "$0")/.."

SKIP_BUILD=0
for arg in "$@"; do
  case "$arg" in
    --skip-build) SKIP_BUILD=1 ;;
    -h|--help)
      sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//'
      exit 0 ;;
    *) echo "未知参数: $arg（--help 看用法）" >&2; exit 2 ;;
  esac
done

if [ "$SKIP_BUILD" != 1 ]; then
  echo "== cargo build --release =="
  cargo build --release
fi

VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)".*/\1/')
ARCH=$(uname -m)
STAGE="dist/apiarist-${VERSION}-linux-${ARCH}"
BUNDLE="${STAGE}.tar.gz"

echo "== 组装 $STAGE =="
rm -rf "$STAGE"
mkdir -p "$STAGE/data"

# 二进制：release 产物直拷（Linux 无扩展名）
for exe in apiarist apiarist-view; do
  if [ ! -f "target/release/$exe" ]; then
    echo "错误: 未找到 target/release/$exe，先跑 ./scripts/build.sh release 或去掉 --skip-build" >&2
    exit 1
  fi
  cp -f "target/release/$exe" "$STAGE/$exe"
  chmod +x "$STAGE/$exe"
done

# 便携标记（ADR 0023 D2）：空文件，exe 同目录存在即数据根落 <exe 目录>/data
: > "$STAGE/APIARIST_PORTABLE"

# 配置模板（脱敏）：密钥一律 env: 引用，不落明文
cat > "$STAGE/apiarist.toml" <<'EOF'
# apiarist 便携版配置（模板）。本文件与可执行文件同目录，数据落 ./data/。
# 密钥推荐 env:VAR_NAME 引用环境变量，不要把明文密钥写进本文件
# （便携目录常随 U 盘 / 网盘分发，明文密钥会跟着走）。
#
# [[provider]]
# name = "local"
# base_url = "http://127.0.0.1:8080/v1"
# api_key = "env:APIARIST_API_KEY"
# default = true
EOF

# 版本与构建信息
GIT_COMMIT=$(git rev-parse --short HEAD 2>/dev/null || echo "unknown")
{
  echo "version: ${VERSION}"
  echo "commit: ${GIT_COMMIT}"
  echo "built: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "arch: ${ARCH}"
} > "$STAGE/VERSION"

# 许可与第三方组件声明
cp LICENSE "$STAGE/LICENSE"
cat > "$STAGE/NOTICE.txt" <<'EOF'
apiarist — Apache-2.0（全文见同目录 LICENSE）。

第三方组件（完整清单以 Cargo.lock 与上游仓库为准）：
- GPUI / GPUI Kit — Zed Industries，Apache-2.0
- Lucide 图标 — ISC License
- rusqlite（bundled SQLite）、rustls、tokio、axum、serde 等 — 各自上游许可证

便携模式说明：
- 本目录为免安装释放目录：配置读 ./apiarist.toml，全部运行数据落 ./data/。
- 视图（apiarist-view）自动拉起同目录内核（apiarist serve），无需手动启动。
- 升级 = 覆盖 apiarist / apiarist-view 二进制，保留 data/ 与 apiarist.toml。
- 迁移已有数据：把 ~/.apiarist 内容整体拷入 ./data/ 即可（布局一致）。
EOF

echo "== 打包 =="
tar -czf "$BUNDLE" -C dist "$(basename "$STAGE")"
( cd dist && sha256sum "$(basename "$BUNDLE")" > "$(basename "$BUNDLE").sha256" )

echo "== 完成 =="
ls -la "$BUNDLE" "$BUNDLE.sha256"
echo "解压即用：tar -xzf $(basename "$BUNDLE") && cd $(basename "$STAGE") && ./apiarist-view"
