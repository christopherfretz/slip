#!/bin/bash
# checks.sh [log]: format, lint and BOTH Clippy forms of the hosted gate, for the worktree in the current directory. The second form
# covers the crates that link Kiln, which the default form leaves out; their list is read from the tree. Read the log to its end.
# Use: cd <worktree>; . tools/env.sh; export CARGO_TARGET_DIR=$SLIP_WORK/target/<package>; bash tools/setup/checks.sh [log]
H="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/heavy.sh"
f=$(grep -rl "const KILN_LINKING" xtask/src | head -1); [ -n "$f" ] || { echo "checks.sh: no KILN_LINKING in xtask/src"; exit 2; }
k=$(python3 - "$f" <<'P'
import re,sys
m=re.search(r'const KILN_LINKING[^=]*=\s*&?\[(.*?)\];',open(sys.argv[1]).read(),re.S)
print(' '.join('-p '+x for x in re.findall(r'"([^"]+)"',m[1])) if m else '')
P
)
case "$k" in *slip_cli*) ;; *) echo "checks.sh: no crate list with slip_cli in $f"; exit 2;; esac
log=${1:-/dev/stdout}; r=0
{ echo "head $(git rev-parse HEAD) edits $(git status --porcelain -uno | wc -l) crates $k"
  cargo fmt --all --check; c=$?; echo "fmt rc $c"; r=$((r|c))
  bash "$H" cargo xtask lint; c=$?; echo "lint rc $c"; r=$((r|c))
  bash "$H" cargo clippy --all-targets -- -D warnings; c=$?; echo "clippy default rc $c"; r=$((r|c))
  bash "$H" cargo clippy $k --all-targets -- -D warnings; c=$?; echo "clippy kiln rc $c"; r=$((r|c)); echo "checks rc $r"; } > "$log" 2>&1
exit $r
