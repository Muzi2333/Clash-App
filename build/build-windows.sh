#!/usr/bin/env bash
# 构建 Clash Windows 壳：UI 构建 → 资源暂存 → clash-core sidecar → Tauri 构建。
#
# 环境变量：
#   CORE_SRC    Clash-Core 源码目录（默认 ../Clash-Core）；用于本机构建 clash-core.exe
#   CORE_BIN    指定现成的 clash-core.exe（优先于 CORE_SRC；CI 从 Core Release 下载并校验后传入）
#   GO          go 可执行文件（默认 go）
#   CLASH_VERSION  App 版本（默认读取仓库根 VERSION）
#   TAURI_BUILD 非空时执行 Tauri 打包（默认 `cargo build` 验证编译）
#   TAURI_CLI   Tauri CLI 命令（默认 `cargo tauri`；CI 可为 `npx --yes @tauri-apps/cli@2`）
#   TAURI_BUILD_ARGS 追加给 Tauri CLI 的参数（如 --debug / --bundles nsis）
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

CORE_SRC="${CORE_SRC:-$ROOT/../Clash-Core}"
GO="${GO:-go}"
VERSION="${CLASH_VERSION:-${APP_VERSION:-$(tr -d '[:space:]' < "$ROOT/VERSION" 2>/dev/null || echo 0.1.0-dev)}}"
TAURI_CLI="${TAURI_CLI:-cargo tauri}"
TARGET_TRIPLE="x86_64-pc-windows-msvc"
TAURI_DIR="$ROOT/platforms/windows/src-tauri"
BIN_DIR="$TAURI_DIR/binaries"
RES="$ROOT/platforms/windows/resources"

echo "==> [1/4] Build UI (Vue 3 SPA, version=$VERSION)"
(
  cd "$ROOT/ui"
  [ -d node_modules ] || npm ci
  VITE_APP_VERSION="$VERSION" npm run build
)

echo "==> [2/4] Stage UI dist + core resources"
rm -rf "$RES/public"
mkdir -p "$RES/public"
cp -R "$ROOT/ui/dist/." "$RES/public/"

mkdir -p "$RES/core"
if [ ! -f "$RES/core/bundled-core.json" ]; then
  echo "ERROR: 缺少 platforms/windows/resources/core/bundled-core.json" >&2
  exit 1
fi
TAG="$(node -e "console.log(require(process.argv[1]).tag)" "$RES/core/bundled-core.json")"
ZIP="$RES/core/mihomo-windows-amd64-v2-${TAG}.zip"
if [ ! -f "$ZIP" ]; then
  LOCAL_WIN_CORE="${CLASH_WIN_CORE_DIR:-$ROOT/../Clash-Win/resources/core}"
  LOCAL_ZIP="$LOCAL_WIN_CORE/mihomo-windows-amd64-v2-${TAG}.zip"
  if [ -f "$LOCAL_ZIP" ]; then
    cp "$LOCAL_ZIP" "$ZIP"
    echo "    copied bundled core from $LOCAL_ZIP"
  else
    URL="https://github.com/MetaCubeX/mihomo/releases/download/${TAG}/mihomo-windows-amd64-v2-${TAG}.zip"
    echo "    downloading bundled core: $URL"
    curl -fL --retry 3 -o "$ZIP" "$URL"
  fi
fi
if [ ! -f "$RES/core/wintun.dll" ]; then
  LOCAL_WINTUN="${CLASH_WIN_CORE_DIR:-$ROOT/../Clash-Win/resources/core}/wintun.dll"
  if [ -f "$LOCAL_WINTUN" ]; then
    cp "$LOCAL_WINTUN" "$RES/core/wintun.dll"
  else
    echo "WARNING: 缺少 resources/core/wintun.dll（TUN 需要）；请放入该文件或设 CLASH_WIN_CORE_DIR" >&2
  fi
fi
node - "$RES/core" "$TAG" <<'NODE'
const fs = require('fs'), path = require('path'), crypto = require('crypto')
const dir = process.argv[2], tag = process.argv[3]
const meta = JSON.parse(fs.readFileSync(path.join(dir, 'bundled-core.json'), 'utf8'))
const zip = path.join(dir, `mihomo-windows-amd64-v2-${meta.tag}.zip`)
const buf = fs.readFileSync(zip)
const sha = crypto.createHash('sha256').update(buf).digest('hex')
if ((meta.size && buf.length !== meta.size) || sha !== String(meta.sha256).toLowerCase()) {
  console.error(`bundled core 校验失败: size=${buf.length} sha=${sha} tag=${tag}`)
  process.exit(1)
}
console.log(`    bundled core verified: ${path.basename(zip)} (${buf.length} bytes)`)
NODE

echo "==> [3/4] Build clash-core sidecar (windows/amd64)"
mkdir -p "$BIN_DIR"
OUT="$BIN_DIR/clash-core-${TARGET_TRIPLE}.exe"
if [ -n "${CORE_BIN:-}" ]; then
  cp "$CORE_BIN" "$OUT"
elif [ -d "$CORE_SRC/cmd/clash-core" ]; then
  (
    cd "$CORE_SRC"
    CGO_ENABLED=0 GOOS=windows GOARCH=amd64 "$GO" build -trimpath -ldflags "-s -w" -o "$OUT" ./cmd/clash-core
  )
else
  echo "ERROR: 找不到 Clash-Core 源码（$CORE_SRC）；请设 CORE_SRC 或 CORE_BIN" >&2
  exit 1
fi
cp "$OUT" "$BIN_DIR/clash-core.exe"

echo "==> [4/4] Build Tauri shell"
(
  cd "$TAURI_DIR"
  if [ -n "${TAURI_BUILD:-}" ]; then
    # 版本以仓库根 VERSION 为准（覆盖 tauri.conf.json 的固定值）
    $TAURI_CLI build --config "{\"version\":\"${VERSION}\"}" ${TAURI_BUILD_ARGS:-}
  else
    cargo build
  fi
)
echo "==> Done."
