. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/597 RUST_TEST_THREADS=6; cd $BUILD/wt/597; O=$BUILD/target/597
K='-p slip_kiln -p slip_digest -p slip_script -p slip_refactor -p slip_cli'
bash $BUILD/heavy.sh cargo clippy --all-targets -- -D warnings > $O/clippy1.log 2>&1; echo "clippy default $?"
bash $BUILD/heavy.sh cargo clippy $K --all-targets -- -D warnings > $O/clippy2.log 2>&1; echo "clippy kiln $?"
cargo fmt --all --check >/dev/null; echo "fmt $?"
