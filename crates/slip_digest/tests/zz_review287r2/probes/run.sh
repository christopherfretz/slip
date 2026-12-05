#!/usr/bin/env bash
# usage: run.sh <label> <dir-with-A1.cpp,A2.cpp[,A3.cpp]>  ; runs prove-clang.sh on them (cohort), and A2 alone
set -u
label=$1; src=$2
SCRIPT=${SCRIPT:-/Volumes/AgentWork/slip-helper/slip/.worktrees/review-287r2/crates/slip_digest/tests/head_coverage/k7-partial/prove-clang.sh}
BOX=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-287r2/crates/slip_digest/tests/head_coverage/k7-partial/proof-box.h
W=/build/slip-helper/zz-review-287r2/p
mk() { # root names...
  local root=$1; shift; rm -rf "$root"; mkdir -p "$root"; : > "$root/cases.txt"
  for n in "$@"; do mkdir "$root/Leak-$n"; cp "$src/$n.cpp" "$root/Leak-$n/main.cpp"; cp "$BOX" "$root/Leak-$n/proof.h"
    for h in "$src/$n".h.*; do [ -e "$h" ] && cp "$h" "$root/Leak-$n/${h##*.h.}"; done
    echo "Leak-$n" >> "$root/cases.txt"; done
}
names=$(cd "$src" && ls *.cpp | sed 's/\.cpp$//' | sort)
mk "$W/$label" $names
n=$(echo $names | wc -w)
echo "== $label cohort ($names)"; bash "$SCRIPT" "$W/$label" "$n" 2>&1 | head -8; echo "exit ${PIPESTATUS[0]}"
last=$(echo $names | awk '{print $NF}')
mk "$W/$label-alone" $last
echo "== $label $last alone"; bash "$SCRIPT" "$W/$label-alone" 1 2>&1 | head -4; echo "exit ${PIPESTATUS[0]}"
