cd $BUILD/wt/784/crates/slip_cli; export CARGO_MANIFEST_DIR=$PWD
T=$BUILD/target/784/debug/deps/migrate_run-643f7a39a46ccd09
for t in $($T --list placeholder_parameters 2>/dev/null | sed -n 's/: test$//p'); do /usr/bin/time -f "$t %U %S" $T --test-threads 1 --exact $t 2>&1 >/dev/null | tail -n1; done > $BUILD/784r/cpu784.txt
cd ../slip_digest; export CARGO_MANIFEST_DIR=$PWD; H=$(ls -t $BUILD/target/784/debug/deps/head_coverage-* | grep -v '\.d$' | head -1)
/usr/bin/time -f "head_coverage placeholder %U %S" $H --test-threads 1 placeholder_parameters 2>&1 >/dev/null | tail -n1 >> $BUILD/784r/cpu784.txt
echo "cpu784 done $(date +%T)" >> $BUILD/784r/done
