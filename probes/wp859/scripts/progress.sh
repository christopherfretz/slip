#!/usr/bin/env bash
# progress.sh NAME RESULT : the recipe's counter on the store of run NAME, as it stands, into RESULT/progress.md
set -uo pipefail
S=$RECIPE_WORK/standin; O=$S/out/$1
{
  echo "# WP-859, progress of the run"; echo
  echo "State at $(date -u +%FT%TZ), $((($(date -u +%s) - $(cat "$O/start")) / 60)) minutes after the start; $([ -e "$O/rc" ] && echo "ended, exit code $(cat "$O/rc")" || echo running)."
  echo "Slip \`1da25103cf07\` with \`SLIP_TRIAL_REACH_HOLDS=1\` and \`SLIP_TRIAL_FRIEND_LINES=1\`, front end \`67e0dfad13bc\`, x86_64, clang++ 19, C++17, level 19, libstdc++ 14.2.0, closed world, engine, destination full, 8 workers."
  echo "A judgment without a \`jr=\` label, or with fewer than 104 readers, is not finished. The tool may delete the shards of old judgments; \`judgments.tsv\` keeps every one."
  echo; echo '```'
  python3 -I "$RECIPE_DIR/count_accepted.py" --jobs 2 --slip "$S/bin/slip" --store "$O/store" --rounds-dir "$O/rounds"
  echo '```'
} > "$2/progress.md"
