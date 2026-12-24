#!/usr/bin/env bash
# 本机打包（当前平台 / 当前架构）。多架构与发版由 CI 的 release.yml 负责。
# 用法：scripts/package.sh [target-triple] [--check-only] [--install]
# 平台按 uname 自动识别，--bundles 显式指定（Tauri 2：逗号分隔）：
#   macOS -> app,dmg    Linux -> deb,appimage    Windows -> msi,nsis
# 末尾做产物自检：版本号 / 大小 / 本平台安装包齐全且命名含版本，任一不过即非零退出。
# macOS 打包自动使用本机证书（未设 APPLE_SIGNING_IDENTITY 时探测 NetworkMonitor Local Signing），
# 自检会校验 codesign；--install 在自检通过后备份旧 app、安装到 /Applications 并启动。
# YILAN_BUNDLE_DIR 可覆盖自检目录；YILAN_PLATFORM=darwin|linux|windows 可覆盖平台识别；
# --check-only 只跑自检不打包（用于本地验证三平台命名与失败路径）。
set -euo pipefail
cd "$(dirname "$0")/.."

CHECK_ONLY=0
INSTALL=0
TARGET=""
for arg in "$@"; do
  case "$arg" in
    --check-only) CHECK_ONLY=1 ;;
    --install) INSTALL=1 ;;
    -h|--help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    -*) echo "未知参数：$arg" >&2; exit 2 ;;
    *) if [ -n "$TARGET" ]; then echo "参数过多：$*" >&2; exit 2; fi; TARGET="$arg" ;;
  esac
done

VERSION="$(grep -E '^YILAN_VERSION=' version.env | cut -d= -f2)"
if [ -z "$VERSION" ]; then
  echo "version.env 缺 YILAN_VERSION" >&2
  exit 1
fi
# 打包前先确认四处清单没有漂移：产物版本来自 tauri.conf.json，不一致会打出错版本。
bash scripts/sync-version.sh --check >/dev/null

# 平台识别：默认 uname；YILAN_PLATFORM 只给自检用例覆盖（如 YILAN_PLATFORM=windows --check-only）。
detect_platform() {
  case "${YILAN_PLATFORM:-$(uname -s)}" in
    [Dd]arwin|macos|macOS) echo darwin ;;
    [Ll]inux) echo linux ;;
    MINGW*|MSYS*|CYGWIN*|mingw*|msys*|cygwin*|[Ww]indows) echo windows ;;
    *) echo "不支持的平台：${YILAN_PLATFORM:-$(uname -s)}" >&2; return 1 ;;
  esac
}
PLATFORM="$(detect_platform)"

# macOS：未显式指定签名证书时自动探测本机证书，避免回落 ad-hoc（TCC 授权会因 CDHash 变化失效）。
if [ "$PLATFORM" = "darwin" ] && [ "$CHECK_ONLY" -eq 0 ] && [ -z "${APPLE_SIGNING_IDENTITY:-}" ]; then
  LOCAL_IDENTITY="NetworkMonitor Local Signing"
  if security find-identity -v -p codesigning 2>/dev/null | grep -qF "\"$LOCAL_IDENTITY\""; then
    export APPLE_SIGNING_IDENTITY="$LOCAL_IDENTITY"
    echo "==> 使用本机签名证书：$LOCAL_IDENTITY"
  elif [ "${YILAN_ALLOW_ADHOC:-0}" = "1" ]; then
    echo "==> 未找到签名证书：按 YILAN_ALLOW_ADHOC=1 打 ad-hoc 验证包（会丢 TCC 授权）"
  else
    echo "未找到代码签名证书：请设置 APPLE_SIGNING_IDENTITY，或安装 '$LOCAL_IDENTITY' 证书" >&2
    exit 1
  fi
fi

case "$PLATFORM" in
  darwin) BUNDLES=(app dmg) ;;
  linux) BUNDLES=(deb appimage) ;;
  windows) BUNDLES=(msi nsis) ;;
esac
# Tauri CLI 的 --bundles 接受逗号分隔；macOS 本地只允许 app/dmg，Linux 只允许 deb/appimage 等。
BUNDLES_ARG="$(IFS=,; echo "${BUNDLES[*]}")"

if [ "$CHECK_ONLY" -eq 0 ]; then
  # CI 上锁文件必须一致；本机沿用宽松安装（改 package.json 后不必先更新 lockfile）。
  if [ "${CI:-}" = "true" ]; then
    pnpm install --frozen-lockfile --silent
  else
    pnpm install --silent
  fi
  pnpm --dir ui build

  # 不传 --config：CLI 会把 --config 作为叠加层合并到「主配置 + 平台配置」之后，
  # 等于把 tauri.conf.json 的 productName 又盖回平台覆盖值（Windows 打回中文名导致 WiX 失败）。
  # Tauri CLI 在 workspace 根能自动发现 apps/yilan-desktop/tauri.conf.json，并按目标平台合并 tauri.<platform>.conf.json。
  ARGS=(--bundles "$BUNDLES_ARG")
  if [ -n "$TARGET" ]; then
    ARGS+=(--target "$TARGET")
  fi
  echo "==> tauri build ${ARGS[*]} (version $VERSION, platform $PLATFORM)"
  pnpm exec tauri build "${ARGS[@]}"
fi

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

# 一类安装包：在 dir 下找 pattern，要求存在、非空、文件名含版本。
require_artifact() {
  local label="$1" dir="$2" pattern="$3" found
  found="$(find "$dir" -maxdepth 1 -type f -name "$pattern" 2>/dev/null | head -1 || true)"
  if [ -z "$found" ]; then
    check 0 "$label 存在" "未找到 $dir/$pattern"
    return 0
  fi
  if [ -s "$found" ]; then
    check 1 "$label 存在" "$(du -m "$found" | cut -f1)MB  $(basename "$found")"
  else
    check 0 "$label 存在" "空文件 $found"
  fi
  check "$(has_version "$(basename "$found")")" "$label 版本命名" "$(basename "$found")（期望含 ${VERSION}）"
}

echo "==> 产物自检（${BUNDLE}，平台 ${PLATFORM}，期望 ${BUNDLES_ARG}）"
check "$( [ -d "$BUNDLE" ] && echo 1 || echo 0 )" "产物目录" "$BUNDLE"

if [ "$PLATFORM" = "darwin" ]; then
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
    # 本地 macOS 包必须带证书签名：ad-hoc / linker-signed 包的 CDHash 每次重打包都变，
    # TCC 的屏幕录制、辅助功能授权随之失效并再次索权（M19.1 复审）。仅显式 YILAN_ALLOW_ADHOC=1 放行。
    if command -v codesign >/dev/null 2>&1; then
      if codesign --verify --deep --strict "$APP_DIR" >/dev/null 2>&1; then
        AUTHORITY="$(codesign -dv --verbose=2 "$APP_DIR" 2>&1 | grep -m1 '^Authority=' | cut -d= -f2- || true)"
        check 1 "代码签名" "valid${AUTHORITY:+（${AUTHORITY}）}"
      elif [ "${YILAN_ALLOW_ADHOC:-0}" = "1" ]; then
        echo "  ! 代码签名                    ad-hoc（YILAN_ALLOW_ADHOC=1，仅供验证，会丢 TCC 授权）"
      else
        check 0 "代码签名" "codesign --verify 失败；请用 APPLE_SIGNING_IDENTITY='NetworkMonitor Local Signing' 重打"
      fi
    fi
  else
    check 0 "app 存在" "未找到 $BUNDLE/macos/*.app"
  fi
  require_artifact "dmg" "$BUNDLE/dmg" '*.dmg'
elif [ "$PLATFORM" = "linux" ]; then
  require_artifact "deb" "$BUNDLE/deb" '*.deb'
  require_artifact "AppImage" "$BUNDLE/appimage" '*.AppImage'
else
  require_artifact "msi" "$BUNDLE/msi" '*.msi'
  require_artifact "nsis setup" "$BUNDLE/nsis" '*-setup.exe'
fi

if [ "$FAIL" -ne 0 ]; then
  echo "自检失败：见上方 ✗ 项" >&2
  exit 1
fi
echo "自检通过：版本 $VERSION"

install_macos_app() {
  local src="$1" dest="/Applications/一览.app"
  local backup_root="${YILAN_INSTALL_BACKUP_DIR:-$HOME/Library/Application Support/yilan/install-backups}"
  local stamp backup
  stamp="$(date +%Y%m%d-%H%M%S)"
  backup="$backup_root/一览-旧版-$stamp.app"
  mkdir -p "$backup_root"
  if [ -d "$dest" ]; then
    osascript -e 'tell application id "com.baosfeng.yilan" to quit' >/dev/null 2>&1 || true
    sleep 1
    pkill -f "/Applications/一览.app/Contents/MacOS/yilan-desktop" >/dev/null 2>&1 || true
    sleep 1
    mv "$dest" "$backup"
    echo "  ✓ 已备份旧版 → $backup"
  fi
  ditto "$src" "$dest"
  codesign --verify --deep --strict "$dest"
  open -a "$dest"
  local installed_version
  installed_version="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$dest/Contents/Info.plist" 2>/dev/null || echo '?')"
  echo "  ✓ 已安装并启动 ${dest}（${installed_version}）"
}

if [ "$INSTALL" = "1" ]; then
  if [ "$PLATFORM" = "darwin" ]; then
    APP_SRC="$(find "$BUNDLE/macos" -maxdepth 1 -name '*.app' -type d 2>/dev/null | head -1 || true)"
    if [ -z "$APP_SRC" ]; then echo "安装失败：未找到 $BUNDLE/macos/*.app" >&2; exit 1; fi
    echo "==> 安装到 /Applications"
    install_macos_app "$APP_SRC"
  else
    echo "  ! --install 仅支持 macOS" >&2
  fi
fi
