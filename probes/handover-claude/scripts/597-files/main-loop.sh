. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/597m RUST_TEST_THREADS=6; cd $BUILD/wt/597m
SLIP_BLESS=1 bash $BUILD/heavy.sh cargo test -p slip_script --test api -- effects/zz-loop > $BUILD/target/597/main-loop.log 2>&1; echo exit $? >> $BUILD/target/597/main-loop.log
cat crates/slip_script/tests/api/effects/zz-loop/expect.txt >> $BUILD/target/597/main-loop.log
