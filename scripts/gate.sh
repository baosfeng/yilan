#!/usr/bin/env bash
# 全量门禁：版本一致性、格式、clippy、测试、CLI 冒烟与 UI 检查。
# 用法：scripts/gate.sh [--rust | --ui | --all]   （默认 --all）
#   --rust : 版本清单 + fmt + clippy + cargo test + CLI 冒烟（CI rust job 复用）
#   --ui   : ui check + ui test（CI ui job 复用）
#   --all  : --rust + --ui（本机提交前跑这一条）
# 任一步失败仍继续跑完并汇总；有失败则 exit 1。
set -uo pipefail
cd "$(dirname "$0")/.."

SCOPE="all"
case "${1:-}" in
  ""|--all) ;;
  --rust) SCOPE="rust" ;;
  --ui) SCOPE="ui" ;;
  -h|--help) sed -n '2,7p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
  *) echo "未知参数：$1" >&2; exit 2 ;;
esac
if [ "$#" -gt 1 ]; then echo "参数过多：$*" >&2; exit 2; fi

LOGDIR="$(mktemp -d "${TMPDIR:-/tmp}/yilan-gate.XXXXXX")"
trap 'rm -rf "$LOGDIR"' EXIT
FAILED=0
run_step() {
  local name="$1"; shift
  local log="$LOGDIR/step-$RANDOM.log"
  printf '==> %s\n' "$name"
  if "$@" >"$log" 2>&1; then
    printf '  ✓ %s\n' "$name"
  else
    FAILED=1
    printf '  ✗ %s（末尾日志）\n' "$name"
    tail -120 "$log" | sed 's/^/    /'
  fi
}

if [ "$SCOPE" = "rust" ] || [ "$SCOPE" = "all" ]; then
  run_step "版本清单一致性" bash scripts/sync-version.sh --check
  run_step "fmt" cargo fmt --all -- --check
  run_step "clippy" cargo clippy --workspace --all-targets -- -D warnings
  run_step "rust test" cargo test --workspace
  run_step "CLI 冒烟" bash scripts/cli-smoke.sh
fi
if [ "$SCOPE" = "ui" ] || [ "$SCOPE" = "all" ]; then
  run_step "ui check" pnpm --dir ui check
  run_step "ui test" pnpm --dir ui test
  run_step "接线对账" python3 scripts/audit-wiring.py
  run_step "防复发审计" python3 scripts/audit-pitfalls.py
fi
if [ "$FAILED" -ne 0 ]; then echo "门禁失败"; exit 1; fi
echo "门禁通过"
