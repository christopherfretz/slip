. $ENV_FILE; cd $BUILD/wt/784t; export CARGO_TARGET_DIR=$BUILD/target/784t
bash $BUILD/heavy.sh cargo build --release -p slip_cli --bin slip > $BUILD/784r/cnt/b1.log 2>&1 && cp $BUILD/target/784t/release/slip $BUILD/784r/cnt/slip-guard || { echo "b1 failed" >> $BUILD/784r/done; exit; }
git rev-parse HEAD > $BUILD/784r/cnt/guard.sha
git merge -q --no-edit 3a33c1653b95f799d673b104baab4c6abe1c33f2 > $BUILD/784r/cnt/m.log 2>&1 || { echo "merge failed" >> $BUILD/784r/done; exit; }
git rev-parse HEAD > $BUILD/784r/cnt/cure.sha
bash $BUILD/heavy.sh cargo build --release -p slip_cli --bin slip > $BUILD/784r/cnt/b2.log 2>&1 && cp $BUILD/target/784t/release/slip $BUILD/784r/cnt/slip-cure
echo "cnt builds rc $? $(date +%T)" >> $BUILD/784r/done
