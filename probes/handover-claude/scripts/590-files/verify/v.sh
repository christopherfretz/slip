E=${SLIP:-$BUILD/target/636/release/slip}; R=$(readlink -f $1); D=$BUILD/590-scratch/verify/$2; [ -d $D ] && find $D -delete; mkdir -p $D
cp -r $R/src/own $D/own
for f in $D/own/*; do b=$(basename $f)
 case $b in m.cpp|s.h|zz.cpp) sed -i 's/^namespace legacy/namespace acme/' $f;; esac; done
echo "$4" > $D/own/$3
DECL=$(ls $R/st/declared/*.decl)
$E plan --closed-world --db $R/cdb.json --store $D/st > $D/plan 2>&1; P=$(ls $D/st/plans | sed 's/.plan//')
$E parse --plan $P --store $D/st --owned $R/src/own --readonly $R/src/dep -j 2 > $D/parse 2>&1 || tail -3 $D/parse
$E verify --plan $P --declared $DECL --root $R/src/own --post $D/own --store $D/st --report $D/rep.json --findings 20 --locate 5 -j 2 > $D/out 2>&1; echo "== $2 exit $?"; grep "^verdict\|outcome_verdict\|^slip:\|^finding\|^ " $D/out | cut -c1-330 | head -${N:-24}
