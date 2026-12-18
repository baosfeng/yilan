#!/usr/bin/env python3
"""把 LiteLLM model_prices_and_context_window.json 精简成仓库内嵌快照（gzip -9，固定 mtime）。

用法：python3 scripts/update-litellm-pricing.py <raw.json> <out.json.gz>
只保留有数值 input/output 价目的条目与 5 个字段；抓取时间常量在
crates/yilan-core/src/token/litellm.rs 的 EMBEDDED_CAPTURED_MS，手工同步。
"""
import gzip
import json
import sys

FIELDS = [
    "input_cost_per_token",
    "output_cost_per_token",
    "cache_read_input_token_cost",
    "cache_creation_input_token_cost",
]

def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    raw = json.load(open(sys.argv[1], encoding="utf-8"))
    slim = {}
    for model_id, entry in raw.items():
        if model_id == "sample_spec" or not isinstance(entry, dict):
            continue
        if not isinstance(entry.get("input_cost_per_token"), (int, float)):
            continue
        if not isinstance(entry.get("output_cost_per_token"), (int, float)):
            continue
        row = {field: entry[field] for field in FIELDS if isinstance(entry.get(field), (int, float))}
        if entry.get("litellm_provider"):
            row["litellm_provider"] = entry["litellm_provider"]
        slim[model_id] = row
    data = json.dumps(slim, separators=(",", ":"), sort_keys=True, ensure_ascii=False).encode()
    with open(sys.argv[2], "wb") as handle:
        handle.write(gzip.compress(data, 9, mtime=0))
    print(f"entries={len(slim)} raw_bytes={len(data)} gz_bytes={len(gzip.compress(data, 9, mtime=0))}")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
