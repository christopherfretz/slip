#!/bin/bash
# WP-210: release `slip parse` of llvm/lib/Support at each sha: perf summary + shard set (coordinator).
set -u
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/gate-172 || exit 2
source /Volumes/AgentWork/slip-helper/scripts/env.sh
D=/Volumes/AgentWork/slip-helper/.build/wp172-corpus
O=/Volumes/AgentWork/slip-helper/.build/wp210-measure
CORPUS=/build/slip-helper/corpus
DB=$CORPUS/llvm/build/compile_commands.json
for sha in "$@"; do
  git checkout -q --detach "$sha" && git submodule update -q kiln || exit 3
  cargo build -q --release -p slip_cli --bin slip || exit 1
  SLIP="$CARGO_TARGET_DIR/release/slip"
  ST=/build/slip-helper/wp210-store-$sha
  [ -e "$ST" ] && find "$ST" -mindepth 1 -delete
  python3 -I $D/timed.py "$SLIP" parse --db "$DB" --only /llvm/lib/Support/ --store "$ST" -j 8 >/dev/null 2>&1
  RUN=$(ls -1 "$ST"/runs/*/map.0.*.run | tail -n 1)
  echo "$sha $(cargo xtask perf summarize "$RUN" 2>/dev/null | grep -E '^(peak_rss max|cpu_s)' | tr '\n' ' ')"
  (cd "$ST/shards" && find . -name '*.shard' -printf '%f\n' | sort) > "$O/shards-$sha.txt"
  echo "$sha shards $(wc -l < "$O/shards-$sha.txt")"
done
echo done
