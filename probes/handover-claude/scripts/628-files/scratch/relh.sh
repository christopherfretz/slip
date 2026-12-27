cd $BUILD/wt/628m; . $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/628m
H=$(git rev-parse --short=10 HEAD); [ -z "$(git status --porcelain)" ] || { echo dirty; exit 1; }
bash $BUILD/heavy.sh cargo build --release -p slip_cli --bin slip > $BUILD/628-scratch/relh.log 2>&1; rc=$?; echo "rc $rc" >> $BUILD/628-scratch/relh.log
[ $rc = 0 ] && [ "$H" = "$(git rev-parse --short=10 HEAD)" ] && cp $BUILD/target/628m/release/slip $BUILD/628-scratch/slip-$H || exit 1
cd $BUILD/628-scratch; sed "s|$BUILD/628-scratch/slip-f1a|$BUILD/628-scratch/slip-$H|" old.py > oldh.py
nice python3 oldh.py > oldh.txt 2>&1; echo "old rc $?"; cut -c1-330 oldh.txt
