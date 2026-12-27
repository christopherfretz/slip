:
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/619t; cd $BUILD/wt/619t
nice -n 10 bash $BUILD/heavy.sh cargo build --release -p slip_cli > $BUILD/619-scratch/a/r4d.log 2>&1; r=$?
grep -A9 "^error" $BUILD/619-scratch/a/r4d.log | head -60
[ $r = 0 ] && cp $BUILD/target/619t/release/slip $BUILD/619-scratch/a/slip-zz4; echo build $r
