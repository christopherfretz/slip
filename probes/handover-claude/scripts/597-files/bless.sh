cd $BUILD/wt/597; . $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/597 RUST_TEST_THREADS=6
SLIP_BLESS=1 bash $BUILD/heavy.sh cargo test -p slip_script --test api -- "$@" > $BUILD/target/597/bless.log 2>&1; echo exit $? >> $BUILD/target/597/bless.log
