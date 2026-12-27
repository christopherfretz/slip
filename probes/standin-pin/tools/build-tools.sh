#!/usr/bin/env bash
set -euo pipefail
source WORKSPACE/project-recipe/env.sh
for t in a b; do
  cd $RECIPE_WORK/wp-816/tool-$t
  L=$RECIPE_WORK/standin/logs/build-tool-$t.log
  s=$(date +%s); rc=0
  cargo build --release -p slip_cli --bin slip > $L 2>&1 || rc=$?
  echo "tool-$t rc=$rc elapsed=$(( $(date +%s)-s ))s bin=$(recipe_target_dir)/release/slip"
  [ $rc = 0 ] || grep -m1 -A12 '^error' $L
done
