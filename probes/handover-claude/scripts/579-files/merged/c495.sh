. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/579 RUST_TEST_THREADS=6; cd $BUILD/wt/579
bash $BUILD/heavy.sh cargo test -p slip_cli --test migrate_run -- wp495 wp502 wp579 2>&1 | grep "^test\|panicked\|^error" -A2 ; bash $BUILD/heavy.sh cargo clippy -p slip_cli --all-targets -- -D warnings 2>&1 | tail -2; bash $BUILD/heavy.sh cargo xtask lint >/dev/null 2>&1; echo "lint $?"; echo C_DONE
