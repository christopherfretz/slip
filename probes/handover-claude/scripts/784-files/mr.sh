. $ENV_FILE; cd $BUILD/wt/784; export CARGO_TARGET_DIR=$BUILD/target/784
bash $BUILD/heavy.sh cargo test --no-run -p slip_cli --test migrate_run > $BUILD/784r/mr.log 2>&1; r=$?; echo "mr-build rc $r $(date +%T)" >> $BUILD/784r/done; [ $r = 0 ] || exit 1
cd crates/slip_cli; export CARGO_MANIFEST_DIR=$PWD; nice -n 5 $BUILD/target/784/debug/deps/migrate_run-643f7a39a46ccd09 --test-threads 4 placeholder_parameters > $BUILD/784r/mr-run.log 2>&1; echo "mr rc $? $(date +%T) $(grep '^test result' $BUILD/784r/mr-run.log)" >> $BUILD/784r/done
