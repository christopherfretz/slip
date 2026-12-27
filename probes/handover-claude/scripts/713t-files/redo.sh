# the tests that ran while the wrapper gave the old answer, again on the real new product
S=$BUILD/713t-scratch
T=4 D=$BUILD/wt/713t/crates/slip_cli bash $BUILD/696-scratch/slot.sh $S/redo.log $S/migrate_run.r --exact $(cat $S/oldanswer.txt)
grep -E "^test .*FAILED|^test result" $S/redo.log
