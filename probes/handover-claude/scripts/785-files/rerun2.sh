. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/785; cd $BUILD/wt/785
until grep -q "^R migrate" $BUILD/785-scratch/rerun.log; do sleep 5; done
bash $BUILD/heavy.sh cargo test -p slip_cli --test pitfalls -p slip_digest --test tree_spine_corpus --no-fail-fast -- --test-threads 4; echo R pit $?
