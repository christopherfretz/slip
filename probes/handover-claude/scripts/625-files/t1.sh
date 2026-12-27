. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/625
cd $BUILD/wt/625
$BUILD/heavy.sh cargo test -p slip_cli --test migrate_run --no-run > $BUILD/625-scratch/b4.log 2>&1 || exit 1
B=$(grep -o '/[^ )]*deps/migrate_run-[0-9a-f]*\|target[^ )]*deps/migrate_run-[0-9a-f]*' $BUILD/625-scratch/b4.log | tail -1)
cd crates/slip_cli && $B --test-threads 3 wp625 > $BUILD/625-scratch/t1.log 2>&1
