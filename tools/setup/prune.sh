#!/bin/bash
# prune.sh [<name of a kept run>...]: drops the stores of finished library runs. Summary, patch, declaration and rounds stay. Runs younger than two
# hours, and the ones named, keep everything. Look at `df -i` too: file count can run out before space does.
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"; keep=" $* "; M=$SLIP_CORPUS_DIR/llvm/migrate; cd "$M" || exit 1
for d in llvm-mason-*; do
  [ -d "$d" ] || continue
  case "$keep" in *" $d "*) continue;; esac
  [ -n "$(find "$d" -maxdepth 1 -mmin -120)" ] && { echo "recent, kept $d"; continue; }
  for s in migrate-store verify-store; do [ -d "$d/$s" ] && find "$M/$d/$s" -delete; done
done
df -h "$SLIP_WORK" | tail -1; df -i "$SLIP_WORK" | tail -1
