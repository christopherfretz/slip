. $ENV_FILE; cd $BUILD/wt/574; export CARGO_TARGET_DIR=$BUILD/target/574
$BUILD/heavy.sh bash -c 'cargo clippy --keep-going -p slip_kiln -p slip_digest -p slip_script -p slip_refactor -p slip_cli --all-targets -- -D warnings; echo "kiln $?"; cargo test -p slip_model -p slip_reduce -p slip_refactor -p slip_verify -p slip_digest -p slip_cli -p xtask --no-run > /tmp/b10.log 2>&1; echo "build $?"'
echo "exit $?"
