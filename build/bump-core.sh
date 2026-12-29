#!/usr/bin/env bash
# 生成 build/core.lock：锁定 Clash-Core 的发布版本与各平台产物 SHA-256。
#
# 用法：build/bump-core.sh <core-tag> [core-repo]
#   例：build/bump-core.sh v0.1.0
#
# 依赖 GitHub Release 已有 `clash-core-<version>-<os>-<arch>[.exe]` 与 SHA256SUMS.txt
# （由 Clash-Core 的 release.yml 产出）。产物哈希与 Commit 均从远端读取，勿手改 core.lock。
set -euo pipefail

TAG="${1:?用法: build/bump-core.sh <core-tag>（如 v0.1.0）}"
REPO="${2:-Muzi2333/Clash-Core}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${TAG#v}"
BASE="https://github.com/${REPO}/releases/download/${TAG}"

TMP="$(mktemp -d)"
# Git Bash on Windows returns a "C:\..." path from mktemp; normalize it so the
# EXIT cleanup receives a POSIX path.
if command -v cygpath >/dev/null 2>&1; then TMP="$(cygpath -u "$TMP")"; fi
trap 'rm -rf "$TMP"' EXIT

echo "==> 拉取 ${REPO} ${TAG} 的 SHA256SUMS.txt"
curl -fsSL --retry 3 -o "$TMP/SHA256SUMS.txt" "${BASE}/SHA256SUMS.txt"

get_sha() {
  local file="$1"
  local sha
  sha="$(awk -v f="$file" '$2 == f || $2 == ("*" f) { print $1 }' "$TMP/SHA256SUMS.txt" | head -1)"
  if [ -z "$sha" ]; then
    echo "ERROR: SHA256SUMS.txt 缺少 ${file}" >&2
    echo "--- SHA256SUMS.txt ---" >&2
    cat "$TMP/SHA256SUMS.txt" >&2
    exit 1
  fi
  printf '%s' "$sha"
}

echo "==> 解析 tag 对应 commit"
COMMIT="$(git ls-remote "https://github.com/${REPO}.git" "refs/tags/${TAG}^{}" | awk '{print $1}' | head -1)"
if [ -z "$COMMIT" ]; then
  COMMIT="$(git ls-remote "https://github.com/${REPO}.git" "refs/tags/${TAG}" | awk '{print $1}' | head -1)"
fi
if [ -z "$COMMIT" ]; then
  echo "ERROR: 无法解析 ${REPO} 的 tag ${TAG}" >&2
  exit 1
fi

SHA_LINUX_AMD64="$(get_sha "clash-core-${VERSION}-linux-amd64")"
SHA_LINUX_ARM64="$(get_sha "clash-core-${VERSION}-linux-arm64")"
SHA_WINDOWS_AMD64="$(get_sha "clash-core-${VERSION}-windows-amd64.exe")"
SHA_DARWIN_AMD64="$(get_sha "clash-core-${VERSION}-darwin-amd64")"
SHA_DARWIN_ARM64="$(get_sha "clash-core-${VERSION}-darwin-arm64")"

OUT="$ROOT/build/core.lock"
cat > "$OUT" <<EOF
# Clash-Core 版本锁（由 build/bump-core.sh ${TAG} 生成，勿手改）
CORE_REPO=${REPO}
CORE_TAG=${TAG}
CORE_VERSION=${VERSION}
CORE_COMMIT=${COMMIT}
CORE_SHA256_LINUX_AMD64=${SHA_LINUX_AMD64}
CORE_SHA256_LINUX_ARM64=${SHA_LINUX_ARM64}
CORE_SHA256_WINDOWS_AMD64=${SHA_WINDOWS_AMD64}
CORE_SHA256_DARWIN_AMD64=${SHA_DARWIN_AMD64}
CORE_SHA256_DARWIN_ARM64=${SHA_DARWIN_ARM64}
EOF

echo "==> 已写入 ${OUT}"
cat "$OUT"
