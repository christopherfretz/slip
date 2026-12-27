# s9b.sh <tag>: build the tests and slip of tokdefc, then the unit tests and original_text
cd $BUILD/tokdef; mkdir -p tmp-log; rm -f $BUILD/target/tokdefc2/debug/slip
WT=$BUILD/wt/tokdefc TD=$BUILD/target/tokdefc2 bash build.sh $1
tail -1 bin-$1/out; grep -A12 "^error\|^warning" bin-$1/out | head -40
[ -s bin-$1/slip ] && [ "$(stat -c %s bin-$1/slip)" -gt 100000 ] || { echo "no slip"; exit 1; }
rm -f $BUILD/target/tokdefc2/debug/slip; cp wrap.py $BUILD/target/tokdefc2/debug/slip; ls bin-$1
