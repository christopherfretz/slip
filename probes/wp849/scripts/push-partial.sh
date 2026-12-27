#!/usr/bin/env bash
# push-partial.sh : export what the run has judged so far, check every file, commit, push
set -uo pipefail
S=$STANDIN; O=$S/out/reach; G=$RECIPE_WORK/wp-849/slip; W=$G/probes/wp849/run; cd "$S/scripts"; mkdir -p "$W"
python3 -I shards.py "$S/bin/slip" "$O/snap" "$O/dump"; [ -e "$O/mains.json" ] || python3 -I mains.py "$O"; python3 -I export.py "$O" "$W"
python3 -I -c 'import sys; sys.path.insert(0, "."); from common import scrub
w = open(sys.argv[2], "w")
for l in open(sys.argv[1], errors="replace"):
    l = scrub(l); w.write(l if len(l) <= 1200 else l[:1200] + f" ... [cut, {len(l)} characters]\n")' "$O/migrate.log" "$W/migrate.log"
cp "$O/memory.tsv" "$W/memory.tsv"; cd "$G"; git add -A probes/wp849; bad=0
for f in $(git diff --cached --name-only --diff-filter=d); do "$RECIPE_DIR/leak-check.sh" "$f" > "$S/logs/leak.txt" 2>&1 || { bad=1; head -c 600 "$S/logs/leak.txt"; }; done
[ $bad = 0 ] || { echo "NOT pushed"; exit 1; }
git diff --cached --quiet || git commit -qm "${1:-Partial result of the run with the reach rule on (WP-849)}"
"$RECIPE_DIR/leak-check.sh" --diff origin/wip/849-bank-reach && git push -q origin HEAD:refs/heads/wip/849-bank-reach && git rev-parse HEAD
