. $ENV_FILE; cd $BUILD/wt/784; export CARGO_TARGET_DIR=$BUILD/target/784
t(){ n=$1; shift; bash $BUILD/heavy.sh cargo test --no-fail-fast "$@" > $BUILD/784r/tb-$n.log 2>&1; echo "tb $n rc $? $(date +%T) $(grep '^test result' $BUILD/784r/tb-$n.log | awk '{p+=$4;f+=$6;i+=$8} END{print p" passed "f" failed "i" ignored"}')" >> $BUILD/784r/done; }
t digest -p slip_digest --lib --test head_coverage --test tree_spine --test tree_spine_corpus --test differ --test equal --test indeterminate --test tables -- --test-threads 4
t cli -p slip_cli --test verify --test pitfalls -- --test-threads 4
t mr -p slip_cli --test migrate_run -- --test-threads 4 placeholder_parameters trait_builtin_constrained wp438_judge
t xtask -p xtask -- --test-threads 4
bash $BUILD/checks.sh $BUILD/784r/checks784.log; echo "checks784 $(tail -n1 $BUILD/784r/checks784.log) $(date +%T)" >> $BUILD/784r/done
