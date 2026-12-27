#!/bin/bash
# WP-577 at the second merge (sha in $BUILD/577-scratch/m2.sha). One step at a time, in the background:
#   bash rest.sh build | named | checks | suites | matrix-head | matrix-main   (the matrix steps go on after the last logged program)
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/577 PYTHONDONTWRITEBYTECODE=1 GO_N=1; unset HEAVY_FIRST; cd $BUILD/wt/577 || exit 1
S=$BUILD/577-scratch; D=$NOTES/577-files; H="bash $BUILD/heavy.sh"; P="-p slip_refactor -p slip_digest -p slip_cli"
[ "$(git rev-parse HEAD)" = "$(cat $S/m2.sha)" ] && [ -z "$(git status --short)" ] || { echo "wrong head or a changed tree"; exit 1; }
sum() { echo "$1: binaries ok $(grep -c '^test result: ok' $1) failed $(grep -c '^test result: FAILED' $1) passed $(sed -n 's/^test result.* \([0-9]*\) passed.*/\1/p' $1 | awk '{s+=$1} END {print s}')"; grep "FAILED$\|^error" $1; }
left() { python3 - "$1" <<'Q'
import sys; sys.path.insert(0,'$NOTES/577-files')
from progs import P
from forms import F
import os,collections
n=collections.Counter(l.split()[1] for l in open(sys.argv[1]) if len(l.split())>8) if os.path.exists(sys.argv[1]) else {}
print(','.join(k for k in dict(P,**F) if n.get(k,0)<2))
Q
}
matrix() { L=$S/mx-$2-23.log; N=$(left $L); [ -z "$N" ] || python3 $D/go.py $1 $N ord,lad 23 >> $L 2>&1; python3 $D/lam.py $1 23 > $S/mx-$2-lam.log 2>&1; wc -l $L $S/mx-$2-lam.log; grep -h "^WRONG\|^STOP" $L $S/mx-$2-lam.log; }
case $1 in
build) $H cargo test $P --lib --bins --tests --no-run; cmp $CARGO_TARGET_DIR/debug/slip $S/bin-m2/slip-m2 && echo "same binary";;
named) $H cargo test --no-fail-fast $P --lib --bins --tests -- wp577 wp569 wp580 using_enum wp476 --test-threads 4 > $S/n-named.log 2>&1; echo "rc $?"; sum $S/n-named.log;;
checks) bash $BUILD/checks.sh $S/checks6.log; grep " rc \|^head\|^error" $S/checks6.log;;
suites) $H cargo test --no-fail-fast $P --lib --bins --tests -- --test-threads 3 > $S/n-suites.log 2>&1; echo "rc $?"; sum $S/n-suites.log;;
matrix-head) matrix $S/bin-m2/slip-m2 m2;;
matrix-main) [ -f $S/bin-main2/slip-main2 ] || { mkdir -p $S/bin-main2; cp $BUILD/target/main-48cf25e600/release/slip $S/bin-main2/slip-main2; } || exit 1; matrix $S/bin-main2/slip-main2 main2;;
esac
echo "$1 done"
