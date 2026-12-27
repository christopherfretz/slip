#!/usr/bin/env bash
# before.sh : the checks before the run, inside a shell that sourced env.sh: the unmoved BasicTests, the 104 units and 318 owned files, the tool's identity
set -euo pipefail
S=$RECIPE_WORK/standin; TREE=root; export ROOT=$S/$TREE WORK=$S/work LOGS=$S/work/setup-logs; T=$RECIPE_WORK/wp-859/slip
echo "listed $(grep -c '^  ' "$LOGS/ref-list.txt")"; grep -E '^\[  (PASSED|FAILED|SKIPPED)' "$LOGS/ref-run.txt" | head -3
k=$(tm_slots 1024); tm_fixed "$k" python3 -I "$(dirname "$0")/select.py"
[ "$(grep -cE 'fmodule|include-pch|\.pcm|\.gch|bmi-image' "$WORK/compile_commands.json")" = 0 ] || { echo "module or PCH flags"; exit 1; }
grep -o 'clang++-19' "$WORK/compile_commands.json" | sort | uniq -c; grep -oE '\-std=[a-z+0-9]+' "$WORK/compile_commands.json" | sort | uniq -c
[ "$(git -C "$T" rev-parse HEAD)" = 1da25103cf073b176a30f42c2182425f2f258667 ] && [ -z "$(git -C "$T" status --porcelain)" ] || { echo "tool worktree changed"; exit 1; }
mkdir -p "$S/bin"; cp "$(cd "$T" && recipe_target_dir)/release/slip" "$S/bin/slip"; sha256sum "$S/bin/slip" | cut -c1-16; "$S/bin/slip" --version
