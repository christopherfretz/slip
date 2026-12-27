cd $BUILD/wt/472f; . $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/472f
git diff --stat | cat; cargo fmt -p slip_cli
bash $BUILD/checks.sh $BUILD/631r/checks2.log; grep " rc \|^error" $BUILD/631r/checks2.log
bash $BUILD/631r/t.sh $BUILD/631r/last.log --lib --test migrate_run --no-fail-fast -- wp631 start_up; grep "test result\|FAILED\|^rc" $BUILD/631r/last.log
bash $BUILD/631r/t.sh $BUILD/631r/lib.log --lib; grep "test result\|FAILED\|^rc" $BUILD/631r/lib.log
