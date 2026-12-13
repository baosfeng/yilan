#!/usr/bin/env bash
# 版本号唯一真源是 version.env，本脚本把它同步到各处清单。
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="$(grep -E '^YILAN_VERSION=' version.env | cut -d= -f2)"
if [ -z "$VERSION" ]; then echo "version.env 缺 YILAN_VERSION" >&2; exit 1; fi
echo "syncing version $VERSION"

python3 - "$VERSION" <<'PY'
import json, re, sys, pathlib
v = sys.argv[1]

def sub(path, pattern, repl):
    p = pathlib.Path(path)
    s = p.read_text()
    s2, n = re.subn(pattern, repl, s, count=1)
    if n == 0:
        raise SystemExit(f'pattern not found in {path}: {pattern}')
    p.write_text(s2)

# tauri.conf.json
conf = pathlib.Path('apps/yilan-desktop/tauri.conf.json')
d = json.loads(conf.read_text())
d['version'] = v
conf.write_text(json.dumps(d, ensure_ascii=False, indent=2) + '\n')

# package.json / ui/package.json（只在 version 字段）
for path in ('package.json', 'ui/package.json'):
    p = pathlib.Path(path)
    d = json.loads(p.read_text())
    d['version'] = v
    p.write_text(json.dumps(d, ensure_ascii=False, indent=2) + '\n')

# Cargo workspace
sub('Cargo.toml', r'(?m)^version = "[^"]+"$', f'version = "{v}"')
PY

echo done
