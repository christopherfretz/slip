#!/usr/bin/env bash
# Review of WP-265 (probe): compile and run each evasion shape with plain rustc.
cd "$(dirname "$0")/zz_review-265_compile" || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
OUT=/build/slip-helper/zz-review-265/compile; mkdir -p "$OUT"
for f in *.rs; do
  n=${f%.rs}
  if rustc --edition 2024 -O -o "$OUT/$n" "$f" > "$OUT/$n.log" 2>&1; then
    echo "$n: COMPILES; run: $("$OUT/$n" 2>&1 | tail -1)"
  else
    echo "$n: DOES NOT COMPILE: $(grep -m1 '^error' "$OUT/$n.log")"
  fi
done
