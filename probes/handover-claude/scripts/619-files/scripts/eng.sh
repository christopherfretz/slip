# a merge of the engine's current head into the trial, and the same rules binary on it
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/619t; cd $BUILD/wt/619t; A=$BUILD/619-scratch/a
until [ -x $A/slip-r24n ]; do sleep 5; done; sleep 5
[ -z "$(git status --porcelain)" ] || { echo dirty; git status --short; exit 1; }
git merge --no-edit -m "trial: judged engine, 1165b382e9" 1165b382e9 2>&1 | tail -5
[ -z "$(git status --porcelain)" ] || { echo conflict; git status --short | head -30; exit 1; }
git rev-parse HEAD; git apply $A/rules.diff || exit 3
nice -n 10 bash $BUILD/heavy.sh cargo build --release -p slip_cli > $A/eng.log 2>&1 && cp $BUILD/target/619t/release/slip $A/slip-ze; echo eng $?; grep -A9 "^error" $A/eng.log | head -40
git checkout -q crates/slip_digest/src; git status --short
for x in "e1n 0" "e2n c" "e3n x" "e4n v" "e14n 0v" "e24n cv"; do set -- $x; printf '#!/bin/sh\nZZ_MUT=%s exec %s/slip-ze "$@"\n' "$2" $A > $A/slip-$1; chmod +x $A/slip-$1; done
