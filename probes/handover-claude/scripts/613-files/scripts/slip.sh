. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/613m; cd $BUILD/wt/613
bash $BUILD/heavy.sh cargo build -p slip_cli --bin slip > $BUILD/613-scratch/slip.log 2>&1; echo "exit $?" >> $BUILD/613-scratch/slip.log
