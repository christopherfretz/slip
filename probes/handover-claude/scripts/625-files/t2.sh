# t2.sh <log> <filters...>: run named wp625 tests of the last built binary
B=$(ls -t $BUILD/target/625/debug/deps/migrate_run-* | grep -v '\.' | head -1)
L=$1; shift
cd $BUILD/wt/625/crates/slip_cli && $B --test-threads 3 "$@" > $L 2>&1
