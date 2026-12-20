#!/usr/bin/env bash
# macOS 真机冒烟（安装版）：版本 / 代码签名 / 进程 / 菜单栏文本；--snip 追加截图覆盖层自检。
# 用法：scripts/smoke-macos.sh [--snip] [--out DIR]
#   --snip      短暂重启应用触发截图自检（YILAN_SNIP_AUTOSTART），确认覆盖层 layer=1000 后 Esc 退出并恢复。
#   --out DIR   截图与日志输出目录（默认 ../look-evidence/smoke）。
# 需要：已安装 /Applications/一览.app（YILAN_APP 可覆盖）；辅助功能（System Events）与屏幕录制（screencapture）。
set -uo pipefail
cd "$(dirname "$0")/.."

APP="${YILAN_APP:-/Applications/一览.app}"
OUT="${YILAN_SMOKE_OUT:-../look-evidence/smoke}"
WITH_SNIP=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --snip) WITH_SNIP=1; shift ;;
    --out)
      if [ "$#" -lt 2 ]; then echo "--out 需要目录参数" >&2; exit 2; fi
      OUT="$2"; shift 2 ;;
    -h|--help) sed -n '2,7p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "未知参数：$1" >&2; exit 2 ;;
  esac
done

if [ "$(uname -s)" != "Darwin" ]; then echo "smoke-macos 仅支持 macOS" >&2; exit 2; fi
if [ ! -d "$APP" ]; then echo "未找到已安装应用：$APP" >&2; exit 2; fi
mkdir -p "$OUT"
FAILED=0
ok() { printf '  ✓ %s\n' "$1"; }
bad() { printf '  ✗ %s\n' "$1" >&2; FAILED=1; }

echo "==> 安装版：${APP}"
WANT="$(grep -E '^YILAN_VERSION=' version.env | cut -d= -f2)"
GOT="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Contents/Info.plist" 2>/dev/null || echo '?')"
if [ "$GOT" = "$WANT" ]; then ok "版本 ${GOT}"; else bad "版本 ${GOT}，期望 ${WANT}（运行 pnpm package:install）"; fi

if codesign --verify --deep --strict "$APP" >/dev/null 2>&1; then
  SIG="$(codesign -dv --verbose=2 "$APP" 2>&1 | grep -E '^(Authority|Identifier)=' | tr '\n' ' ')"
  ok "代码签名有效 ${SIG}"
else
  bad "代码签名无效（运行 pnpm package:install 用本机证书重打包）"
fi

BIN="$APP/Contents/MacOS/yilan-desktop"
if ! pgrep -f "$BIN" >/dev/null; then
  echo "  · 应用未运行，启动中"
  open -a "$APP"
  sleep 3
fi
if pgrep -f "$BIN" >/dev/null; then ok "进程运行中 pid=$(pgrep -f "$BIN" | head -1)"; else bad "进程未启动"; fi

MENU="$(osascript -e 'tell application "System Events" to get name of every menu bar item of menu bar 2 of application process "yilan-desktop"' 2>/dev/null | head -1)"
if [ -n "$MENU" ]; then
  ok "菜单栏：${MENU}"
  case "$MENU" in *"--"*) bad "菜单栏出现初始占位 --" ;; esac
  case "$MENU" in *"—"*) echo "  ! 菜单栏含缺失占位 —（启用过 Token 指标时检查首扫状态或数据源）" ;; esac
  screencapture -x "$OUT/screen-menubar.png" 2>/dev/null || true
else
  bad "读不到菜单栏项（辅助功能权限缺失，或菜单栏指标全部关闭）"
fi

if [ "$WITH_SNIP" = "1" ]; then
  echo "==> 截图覆盖层自检（重启应用触发 YILAN_SNIP_AUTOSTART）"
  pkill -f "$BIN" >/dev/null 2>&1 || true
  sleep 1
  nohup env YILAN_SNIP_AUTOSTART=1500 "$BIN" > "$OUT/snip-selftest.log" 2>&1 &
  cat > "$OUT/window_list.swift" <<'SWIFT'
import CoreGraphics
import Foundation
let opts: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
if let list = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) as? [[String: Any]] {
  for w in list {
    let owner = w[kCGWindowOwnerName as String] as? String ?? ""
    let layer = w[kCGWindowLayer as String] as? Int ?? 0
    let bounds = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
    if owner == "一览" || owner == "yilan-desktop" {
      print("owner=\(owner) layer=\(layer) width=\(bounds["Width"] ?? "") height=\(bounds["Height"] ?? "") name=\(w[kCGWindowName as String] as? String ?? "")")
    }
  }
}
SWIFT
  QUERY=""
  if command -v swiftc >/dev/null 2>&1; then
    swiftc -O "$OUT/window_list.swift" -o "$OUT/window_list" >/dev/null 2>&1 || true
    if [ -x "$OUT/window_list" ]; then QUERY="$OUT/window_list"; fi
  fi
  if [ -z "$QUERY" ]; then
    echo "  ! 缺少 swiftc，跳过覆盖层层级校验（仅确认日志）"
  fi
  LAYER=""
  for _ in $(seq 1 20); do
    if [ -n "$QUERY" ]; then
      LAYER="$("$QUERY" 2>/dev/null | grep 'owner=一览' | grep 'layer=1000' | head -1 || true)"
    fi
    if [ -n "$LAYER" ]; then break; fi
    sleep 0.5
  done
  if [ -n "$LAYER" ]; then
    ok "覆盖层：${LAYER}"
  elif [ -n "$QUERY" ]; then
    bad "未发现 layer=1000 的覆盖层（检查屏幕录制权限或 $OUT/snip-selftest.log）"
  else
    grep -q '延时截图抓屏完成\|覆盖层已上屏' "$OUT/snip-selftest.log" 2>/dev/null && ok "覆盖层日志已上屏（layer 未校验）" || bad "覆盖层未出现（见 $OUT/snip-selftest.log）"
  fi
  screencapture -x "$OUT/screen-overlay.png" 2>/dev/null || true
  osascript -e 'tell application "System Events" to key code 53' >/dev/null 2>&1 || true
  sleep 0.6
  pkill -f "$BIN" >/dev/null 2>&1 || true
  sleep 0.6
  open -a "$APP"
  sleep 3
  pgrep -f "$BIN" >/dev/null && ok "自检后已恢复正常启动" || bad "自检后应用未恢复运行"
  MISMATCH="$(log show --last 2m --style compact --predicate 'process == "tccd" AND eventMessage CONTAINS "Failed to match existing code requirement"' 2>/dev/null | grep -c 'com.baosfeng.yilan' || true)"
  if [ "${MISMATCH:-0}" = "0" ]; then ok "TCC 授权匹配（无 Failed to match 记录）"; else bad "tccd 有 ${MISMATCH} 条 Failed to match 记录（签名或 CDHash 变化）"; fi
fi

if [ "$FAILED" -ne 0 ]; then echo "冒烟失败"; exit 1; fi
echo "冒烟通过（输出目录：${OUT}）"
