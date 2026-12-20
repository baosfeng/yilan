#!/usr/bin/env bash
# CLI 冒烟：构建 debug 二进制，校验 --cli version 与 version.env 一致，并跑通 status/billing/token。
# 用法：scripts/cli-smoke.sh    （CI rust job 与 local gate 共用；YILAN_BIN 可覆盖二进制路径）
set -euo pipefail
cd "$(dirname "$0")/.."

BIN="${YILAN_BIN:-target/debug/yilan-desktop}"
# 总是让 cargo 判定是否需要重建：只看文件存在会用到旧版本的 debug 二进制（版本号对不上）。
if [ -z "${YILAN_BIN:-}" ]; then
  cargo build -p yilan-desktop --bin yilan-desktop
fi
if [ -f "$BIN.exe" ]; then BIN="$BIN.exe"; fi
VERSION="$(grep -E '^YILAN_VERSION=' version.env | cut -d= -f2)"
OUT="$("$BIN" --cli version)"
echo "$OUT"
echo "$OUT" | grep -q "\"version\": \"$VERSION\""
"$BIN" --cli status > /dev/null
"$BIN" --cli billing > /dev/null
"$BIN" --cli token > /dev/null
echo "cli smoke ok: version=$VERSION"
