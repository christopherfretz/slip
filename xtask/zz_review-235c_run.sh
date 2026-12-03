#!/usr/bin/env bash
# Re-check c of WP-235 FR2: apply mutant KEY, eval SNIPPET (cargo calls, one at a time),
# restore the touched files from HEAD, print SHA-256 of the touched files (concatenated)
# before mutating and after restoring. Usage (worktree root): xtask/zz_review-235c_run.sh KEY LOG 'snippet'
set -u
key=$1; log=$2; snippet=$3
mapfile -t touched < <(python3 -I - "$key" <<'PY'
import sys
src=open('xtask/zz_review-235c_mutants.py').read().split('k = sys.argv[1]')[0]
ns={}; exec(src,ns)
seen=[]
for e in ns['M'][sys.argv[1]]:
    if e[0] not in seen: seen.append(e[0])
print("\n".join(seen))
PY
)
before=$(cat "${touched[@]}" | sha256sum | cut -c1-64)
python3 -I xtask/zz_review-235c_mutants.py "$key" >/dev/null || { echo "$key: apply failed"; exit 2; }
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-235c
: > "$log"
eval "$snippet" >> "$log" 2>&1
rc=$?
git checkout -q HEAD -- "${touched[@]}"
after=$(cat "${touched[@]}" | sha256sum | cut -c1-64)
echo "$key rc=$rc before=$before after=$after same=$([ "$before" = "$after" ] && echo yes || echo NO)"
