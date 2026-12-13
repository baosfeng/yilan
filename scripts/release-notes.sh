#!/usr/bin/env bash
# 生成 GitHub Release 说明：标题 + 本版要点（自上一个 v* tag 以来的提交）。
# 用法：scripts/release-notes.sh > notes.md
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="$(grep -E '^YILAN_VERSION=' version.env | cut -d= -f2)"
if [ -z "$VERSION" ]; then
  echo "version.env 缺 YILAN_VERSION" >&2
  exit 1
fi

PREV="$(git describe --tags --abbrev=0 --match 'v*' 2>/dev/null || true)"
if [ -n "$PREV" ] && git rev-parse -q --verify "$PREV" >/dev/null 2>&1; then
  RANGE="$PREV..HEAD"
  echo "## 一览 v$VERSION"
  echo
  echo "相对 $PREV 的变更："
else
  RANGE="HEAD"
  echo "## 一览 v$VERSION"
  echo
  echo "首个正式包，变更范围：最近 30 条提交。"
fi
echo

# 只取提交标题，跳过 merge / 纯发版提交，最多 30 条。
git log --no-merges --pretty=format:'- %s (%h)' "$RANGE" \
  | grep -v -e '^- chore(release)' -e '^- v[0-9]' \
  | head -30 || true
echo
echo
echo "### 安装包"
echo
echo "按平台下载：macOS arm64 / macOS x64 / Linux x64 / Linux arm64 / Windows x64。"
echo "版本号以 `version.env` 为唯一真源，产物内文件名与本说明标题一致。"
