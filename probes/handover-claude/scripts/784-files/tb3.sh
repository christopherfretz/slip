. $ENV_FILE; cd $BUILD/wt/784; export CARGO_TARGET_DIR=$BUILD/target/784; D=$BUILD/784r/done
until grep -q "^tb-ph rc" <(tail -n +$(grep -n "^b3 rc" $D | tail -1 | cut -d: -f1) $D); do sleep 3; done
one() { n=$1; shift; bash $BUILD/heavy.sh cargo test --no-fail-fast "$@" > $BUILD/784r/tb3-$n.log 2>&1; echo "tb3-$n rc $? $(date +%T) $(grep -E '^test result' $BUILD/784r/tb3-$n.log | awk '{p+=$4;f+=$6;i+=$8} END{print p" passed "f" failed "i" ignored"}')" >> $D; }
PATH=$BUILD/gcc16:$PATH one g16 -p slip_cli --test migrate_run -- --test-threads 4 placeholder_parameters::a_file_with_the reflected_template_argument wp636_mixed wp609_gate guide_constraint_rows
one digest -p slip_digest --lib --test head_coverage --test tree_spine --test tree_spine_corpus --test equal --test differ --test indeterminate --test tables -- --test-threads 4
bash $BUILD/checks.sh $BUILD/784r/checks.log; echo "checks: $(tail -1 $BUILD/784r/checks.log) $(date +%T)" >> $D
one cli -p slip_cli --test verify --test verify_wrong_images --test pitfalls -- --test-threads 4
echo "tb3 END $(date +%T)" >> $D
