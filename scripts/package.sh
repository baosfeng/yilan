#!/usr/bin/env bash
# 本机打包（当前架构）。多架构与发版由 CI 的 release.yml 负责。
# 用法：scripts/package.sh [target-triple]
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET="${1:-}"
pnpm install --silent
pnpm --dir ui build

ARGS=(--config apps/yilan-desktop/tauri.conf.json)
if [ -n "$TARGET" ]; then
  ARGS+=(--target "$TARGET")
fi
echo "==> tauri build ${ARGS[*]}"
pnpm exec tauri build "${ARGS[@]}"
