#!/usr/bin/env bash
# 本机打包（当前架构）。多架构与发版由 CI 的 release.yml 负责。
# 用法：scripts/package.sh [target-triple]
# 末尾做产物自检：版本号 / app 大小 / 安装包存在，任一不过即以非零退出。
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET="${1:-}"
VERSION="$(grep -E '^YILAN_VERSION=' version.env | cut -d= -f2)"
if [ -z "$VERSION" ]; then
  echo "version.env 缺 YILAN_VERSION" >&2
  exit 1
fi
# 打包前先确认四处清单没有漂移：产物版本来自 tauri.conf.json，不一致会打出错版本。
bash scripts/sync-version.sh --check >/dev/null

pnpm install --silent
pnpm --dir ui build

ARGS=(--config apps/yilan-desktop/tauri.conf.json)
if [ -n "$TARGET" ]; then
  ARGS+=(--target "$TARGET")
fi
echo "==> tauri build ${ARGS[*]} (version $VERSION)"
pnpm exec tauri build "${ARGS[@]}"

# ---- 产物自检 ----
BUNDLE="target/release/bundle"
if [ -n "$TARGET" ]; then
  BUNDLE="target/$TARGET/release/bundle"
fi
# 自检目录可覆盖：CI / 测试可以指向空目录验证「失败即非零退出」。
BUNDLE="${YILAN_BUNDLE_DIR:-$BUNDLE}"
if [ ! -d "$BUNDLE" ]; then
  echo "自检失败：产物目录 $BUNDLE 不存在" >&2
  exit 1
fi

FAIL=0
check() {
  local ok="$1" label="$2" detail="$3"
  if [ "$ok" = "1" ]; then
    printf '  ✓ %-28s %s\n' "$label" "$detail"
  else
    printf '  ✗ %-28s %s\n' "$label" "$detail" >&2
    FAIL=1
  fi
}

# case 不能直接写在 $( ) 里（模式的右括号会被当成命令替换结束），抽成函数。
has_version() {
  case "$1" in
    *"$VERSION"*) echo 1 ;;
    *) echo 0 ;;
  esac
}

echo "==> 产物自检（${BUNDLE}）"
check "$( [ -d "$BUNDLE" ] && echo 1 || echo 0 )" "产物目录" "$BUNDLE"

# macOS：.app + .dmg + Info.plist 版本
APP_DIR="$(find "$BUNDLE/macos" -maxdepth 1 -name '*.app' -type d 2>/dev/null | head -1 || true)"
if [ -n "$APP_DIR" ]; then
  APP_MB="$(du -sm "$APP_DIR" | cut -f1)"
  check "$( [ "${APP_MB:-0}" -ge 4 ] && echo 1 || echo 0 )" "app 大小" "${APP_MB}MB（下限 4MB）"
  PLIST="$APP_DIR/Contents/Info.plist"
  if [ -f "$PLIST" ]; then
    if command -v plutil >/dev/null 2>&1; then
      PLIST_VERSION="$(plutil -extract CFBundleShortVersionString raw -o - "$PLIST" 2>/dev/null || echo '?')"
    else
      PLIST_VERSION="$(python3 -c 'import plistlib,sys;print(plistlib.load(open(sys.argv[1],"rb")).get("CFBundleShortVersionString","?"))' "$PLIST" 2>/dev/null || echo '?')"
    fi
    check "$( [ "$PLIST_VERSION" = "$VERSION" ] && echo 1 || echo 0 )" "Info.plist 版本" "${PLIST_VERSION}（期望 ${VERSION}）"
  else
    check 0 "Info.plist" "缺失 $PLIST"
  fi
  DMG="$(find "$BUNDLE/dmg" -maxdepth 1 -name '*.dmg' 2>/dev/null | head -1 || true)"
  if [ -n "$DMG" ]; then
    check "$(has_version "$(basename "$DMG")")" "dmg 版本命名" "$(basename "$DMG")"
    check 1 "dmg 存在" "$(du -m "$DMG" | cut -f1)MB"
  else
    check 0 "dmg 存在" "未找到 $BUNDLE/dmg/*.dmg"
  fi
else
  # 非 macOS：接受 deb / rpm / AppImage / msi / exe 任一，仅校验存在与版本命名。
  ARTIFACT="$(find "$BUNDLE" -maxdepth 2 -type f \( -name '*.deb' -o -name '*.rpm' -o -name '*.AppImage' -o -name '*.msi' -o -name '*-setup.exe' \) 2>/dev/null | head -1 || true)"
  if [ -n "$ARTIFACT" ]; then
    check 1 "安装包存在" "$(basename "$ARTIFACT")"
    check "$(has_version "$(basename "$ARTIFACT")")" "安装包版本命名" "$(basename "$ARTIFACT")（期望含 $VERSION）"
  else
    check 0 "安装包存在" "未找到 deb / rpm / AppImage / msi / exe"
  fi
fi

if [ "$FAIL" -ne 0 ]; then
  echo "自检失败：见上方 ✗ 项" >&2
  exit 1
fi
echo "自检通过：版本 $VERSION"
