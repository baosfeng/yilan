#!/usr/bin/env bash
# 发版前置：版本清单一致性 + tag 与 version.env 匹配；stdout 输出纯版本号（供 GITHUB_OUTPUT / 本地查看）。
# 用法：scripts/release-check.sh [--tag <vX.Y.Z>]（默认只在 GITHUB_REF_TYPE=tag 时校验 GITHUB_REF_NAME）
set -euo pipefail
cd "$(dirname "$0")/.."

TAG=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --tag)
      if [ "$#" -lt 2 ]; then echo "--tag 需要值" >&2; exit 2; fi
      TAG="$2"; shift 2 ;;
    -h|--help) sed -n '2,3p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "未知参数：$1" >&2; exit 2 ;;
  esac
done
# stdout 只输出纯版本号（供 preflight 的 GITHUB_OUTPUT 使用）；版本清单与错误走 stderr。
bash scripts/sync-version.sh --check >&2
VERSION="$(grep -E '^YILAN_VERSION=' version.env | cut -d= -f2)"
if [ -z "$TAG" ] && [ "${GITHUB_REF_TYPE:-}" = "tag" ]; then TAG="${GITHUB_REF_NAME:-}"; fi
if [ -n "$TAG" ] && [ "$TAG" != "v$VERSION" ]; then
  echo "tag ${TAG} 与 version.env（v${VERSION}）不一致" >&2
  exit 1
fi
echo "$VERSION"
