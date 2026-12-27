cd $BUILD/702-scratch
bash b.sh slip-mutAB3 || exit 1
grep -q Finished slip-mutAB3.build || { grep -A9 ^error slip-mutAB3.build; exit 1; }
sed 's/slip-mutAB /slip-mutAB3 /;s#o/mB-#o/m3B-#g' mutB.sh > mutB3.sh
bash mutB3.sh > mutB3.out 2>&1
for g in "B" "A B"; do t=3$(echo $g|tr -d ' '); ( for x in $g; do export SLIP_MUT_$x=1; done; T=$t MODES=engine MORE=1 bash tw-more.sh slip-mutAB3 > tw$t.out 2>&1 ); done
echo finished
