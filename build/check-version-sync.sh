#!/usr/bin/env bash
# 校验 Clash-App 与 Clash-Core 版本同步（发布门禁）。
#
# 规则（见 04-命名与构建发布规范.md §3.5）：
#   VERSION == build/core.lock:CORE_VERSION == ${CORE_TAG#v}
# 任意一项不一致即拒绝发布，避免 App 安装包内置不同号的 Core。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_VERSION="$(tr -d '[:space:]' < "$ROOT/VERSION" 2>/dev/null || true)"
LOCK="$ROOT/build/core.lock"
if [ ! -f "$LOCK" ]; then
  echo "ERROR: 缺少 ${LOCK}" >&2
  exit 1
fi
# shellcheck disable=SC1090
. "$LOCK"
CORE_TAG_VERSION="${CORE_TAG#v}"

if [ -z "$APP_VERSION" ] || [ "$APP_VERSION" != "$CORE_VERSION" ] || [ "$APP_VERSION" != "$CORE_TAG_VERSION" ]; then
  echo "ERROR: 版本不同步（App=${APP_VERSION}, core.lock CORE_VERSION=${CORE_VERSION:-}, CORE_TAG=${CORE_TAG:-}）" >&2
  echo "请先发布同号 Clash-Core v${APP_VERSION}，再运行 build/bump-core.sh v${APP_VERSION}" >&2
  exit 1
fi
echo "版本同步校验通过：App=${APP_VERSION} / Core=${CORE_VERSION} (${CORE_TAG})"
