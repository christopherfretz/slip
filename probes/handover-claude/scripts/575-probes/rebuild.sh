#!/bin/bash
# rebuild the mutants in the worktree and save them: rebuild.sh <binary name>
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/575
P=$BUILD/briefs/575-probes; cd $BUILD/wt/575
git -C kiln diff > $P/mutant-kiln.patch; git diff -- crates > $P/mutant-slip.patch
$BUILD/heavy.sh cargo build -p slip_cli > $P/build4.log 2>&1 && cp $BUILD/target/575/debug/slip $P/$1
tail -5 $P/build4.log
