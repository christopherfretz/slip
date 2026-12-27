cd $BUILD/wt/597; . $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/597 RUST_TEST_THREADS=6
out=$1; shift
bash $BUILD/heavy.sh cargo test -p slip_script "$@" > $BUILD/target/597/$out.log 2>&1; echo exit $? >> $BUILD/target/597/$out.log
