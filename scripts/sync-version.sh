#!/usr/bin/env bash
# 版本号唯一真源是 version.env：本脚本把它同步到四处清单，并回读校验。
#
# 用法：
#   scripts/sync-version.sh            # 从 version.env 同步到四处
#   scripts/sync-version.sh 0.2.0      # 先改 version.env，再同步（改一处）
#   scripts/sync-version.sh --check    # 只校验，不写文件；不一致退出 1（CI 用）
set -euo pipefail
cd "$(dirname "$0")/.."

MODE="sync"
NEW_VERSION=""
case "${1:-}" in
  --check|-c) MODE="check" ;;
  "") ;;
  -h|--help) sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
  *) NEW_VERSION="$1" ;;
esac

# Windows runner 上 python3 不一定存在，按 python3 → python 顺序找（Windows CI 只有 python）。
PY=""
for candidate in python3 python; do
  if command -v "$candidate" >/dev/null 2>&1; then
    PY="$candidate"
    break
  fi
done
if [ -z "$PY" ]; then
  echo "需要 python（用于保留 JSON 结构地改版本字段）" >&2
  exit 1
fi

# Windows 上 Python 默认用 cp1252 读写文件；version.env / Cargo.toml 带中文注释，统一走 UTF-8 模式。
"$PY" -X utf8 - "$MODE" "$NEW_VERSION" <<'PYEOF'
import json, pathlib, re, sys

mode, new_version = sys.argv[1], sys.argv[2]
ROOT = pathlib.Path(".")
VERSION_FILE = ROOT / "version.env"
# 四处清单：顺序即展示顺序（与「改一处、四处同步」的验收表一致）
TARGETS = [
    ("Cargo.toml", "workspace.package.version"),
    ("apps/yilan-desktop/tauri.conf.json", "version"),
    ("package.json", "version"),
    ("ui/package.json", "version"),
]
SEMVER = re.compile(r"^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$")


def read_version() -> str:
    text = VERSION_FILE.read_text()
    match = re.search(r"(?m)^YILAN_VERSION=(.+)$", text)
    if not match:
        raise SystemExit("version.env 缺 YILAN_VERSION 行")
    return match.group(1).strip()


def write_version_env(version: str) -> None:
    text = VERSION_FILE.read_text()
    text, count = re.subn(r"(?m)^YILAN_VERSION=.*$", f"YILAN_VERSION={version}", text, count=1)
    if count != 1:
        raise SystemExit("version.env 缺 YILAN_VERSION 行")
    VERSION_FILE.write_text(text)


def cargo_version() -> str:
    text = (ROOT / "Cargo.toml").read_text()
    section = re.search(r"(?ms)^\[workspace\.package\]\n(.*?)(?=^\[|\Z)", text)
    if not section:
        raise SystemExit("Cargo.toml 缺 [workspace.package] 段")
    found = re.search(r"(?m)^version = \"([^\"]+)\"$", section.group(1))
    if not found:
        raise SystemExit("Cargo.toml 的 [workspace.package] 缺 version")
    return found.group(1)


def write_cargo_version(version: str) -> None:
    path = ROOT / "Cargo.toml"
    text = path.read_text()
    section = re.search(r"(?ms)^\[workspace\.package\]\n(.*?)(?=^\[|\Z)", text)
    if not section:
        raise SystemExit("Cargo.toml 缺 [workspace.package] 段")
    body, count = re.subn(r'(?m)^version = "[^"]+"$', f'version = "{version}"', section.group(1), count=1)
    if count != 1:
        raise SystemExit("Cargo.toml 的 [workspace.package] 缺 version")
    path.write_text(text[: section.start(1)] + body + text[section.end(1) :])


def json_version(rel: str):
    data = json.loads((ROOT / rel).read_text())
    return data.get("version")


def write_json_version(rel: str, version: str) -> None:
    path = ROOT / rel
    data = json.loads(path.read_text())
    data["version"] = version
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")


def current(rel: str, key: str):
    if key.startswith("workspace.package"):
        return cargo_version()
    return json_version(rel)


version = new_version.strip() or read_version()
if not SEMVER.match(version):
    raise SystemExit(f"非法版本号：{version}（要求 1.2.3 或带 -pre / +build）")

if mode == "sync":
    if new_version.strip():
        if version == read_version():
            print(f"version.env 已是 {version}，只做同步")
        else:
            write_version_env(version)
            print(f"version.env -> {version}")
    write_cargo_version(version)
    write_json_version("apps/yilan-desktop/tauri.conf.json", version)
    write_json_version("package.json", version)
    write_json_version("ui/package.json", version)

# 同步与校验都回读一遍：文件写成功但内容不对时当场失败。
drift = []
print(f"{'version.env':<40} {read_version()}")
for rel, key in TARGETS:
    got = current(rel, key)
    print(f"{rel:<40} {got}")
    if got != version:
        drift.append((rel, got))

if drift:
    for rel, got in drift:
        print(f"版本不一致：{rel} = {got}，应为 {version}", file=sys.stderr)
    raise SystemExit(1)

if mode == "check":
    print(f"OK：四处版本一致 = {version}")
elif new_version.strip():
    print(f"done：改 version.env 一处，四处已同步为 {version}")
else:
    print("done")
PYEOF
