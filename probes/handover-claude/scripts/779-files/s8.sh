cd $BUILD/tokdef; mkdir -p tmp-log
# cargo puts its own slip back only if it links it anew
rm -f $BUILD/target/tokdefc2/debug/slip
WT=$BUILD/wt/tokdefc TD=$BUILD/target/tokdefc2 bash build.sh $1
tail -1 bin-$1/out; grep -A12 "^error\|^warning" bin-$1/out | head -40
[ "$(stat -c %s bin-$1/slip)" -gt 100000 ] || { echo "no slip"; exit 1; }
rm -f $BUILD/target/tokdefc2/debug/slip; cp wrap.py $BUILD/target/tokdefc2/debug/slip
. $ENV_FILE; export SLIP_REAL=$BUILD/tokdef/bin-$1/slip SLIP_LOG=$BUILD/tokdef/tmp-log
cd $BUILD/wt/tokdefc/crates/slip_cli; $BUILD/tokdef/bin-$1/migrate_run.643f7a39a46ccd09 --test-threads=4 original_text > $BUILD/tokdef/ot.out 2>&1; cut -c1-900 $BUILD/tokdef/ot.out | tail -60
