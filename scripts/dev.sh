#!/usr/bin/env bash
# 本地开发：前端 HMR + debug 版应用。
# debug 构建下 Tauri 读 devUrl（127.0.0.1:1420），改前端即时热更；改 Rust 需重启本脚本。
set -euo pipefail
cd "$(dirname "$0")/.."

pnpm install --silent

pnpm --dir ui dev &
VITE_PID=$!
trap 'kill "$VITE_PID" 2>/dev/null || true' EXIT INT TERM

for _ in $(seq 1 100); do
  curl -sf http://127.0.0.1:1420 >/dev/null 2>&1 && break
  sleep 0.1
done

cargo run -p yilan-desktop
