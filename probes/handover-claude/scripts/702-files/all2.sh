cd $BUILD/702-scratch
bash b.sh slip-mutAB2 || exit 1
grep -q Finished slip-mutAB2.build || { grep -A9 ^error slip-mutAB2.build; exit 1; }
for g in "B" "A B"; do t=2$(echo $g|tr -d ' '); ( for x in $g; do export SLIP_MUT_$x=1; done; T=$t MODES=engine bash tw.sh slip-mutAB2 > tw$t.out 2>&1 ); done
echo finished
