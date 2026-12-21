#!/usr/bin/env bash
# run from the repo root of the head checkout
set -u
P=crates/slip_refactor/src/relocate
for m in "$@"; do
  echo "=== $m"
  python3 -I "$P/zz_wp484r4_mutate.py" . "$m" || continue
  cargo test -p slip_refactor --lib -- wp484 2>&1 | grep -E '^test .*(FAILED|ok)$|test result|panicked at|raw `|forbidden `|^error|^warning: unused' | head -40
  git checkout -q -- crates/slip_refactor/src/relocate/holder.rs crates/slip_refactor/src/relocate/requalify
  git status --porcelain --untracked-files=no
done
