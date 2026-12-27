. $ENV_FILE; cd $BUILD/wt/784t; export CARGO_TARGET_DIR=$BUILD/target/784t D=$BUILD/784r/done
until grep -q "^whole-E rc" $D; do sleep 3; done
git checkout -q -- crates && git checkout -q c72abb3635 -- crates/slip_digest/src/walk.rs crates/slip_digest/src/tree$BUILD.rs || exit 1
PATH=$BUILD/gcc16:$PATH bash $BUILD/heavy.sh cargo test -p slip_cli --test migrate_run -- --test-threads 4 placeholder_parameters::a_file_with_the > $BUILD/784r/m2.log 2>&1; echo "m2 rc $? $(date +%T)" >> $D
git checkout -q HEAD -- crates; bash $BUILD/heavy.sh cargo test -p slip_cli --test migrate_run --no-run > $BUILD/784r/m2b.log 2>&1; echo "m2 restored $(git status --porcelain | wc -l)" >> $D
