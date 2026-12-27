. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/613 RUST_TEST_THREADS=6; cd $BUILD/wt/613
L=$BUILD/613-scratch/$1; bash $BUILD/heavy.sh cargo test -p slip_cli --test verify_wrong_images nominees -- --nocapture --test-threads 5 > $L.log 2>&1; echo "exit $?" >> $L.log
ZZ_MUT=1 bash $BUILD/heavy.sh cargo test -p slip_cli --test verify_wrong_images nominees -- --nocapture --test-threads 5 > $L.mut.log 2>&1; echo "exit $?" >> $L.mut.log
