cd $BUILD/702-scratch
bash b.sh slip-mutAB || exit 1
grep -q Finished slip-mutAB.build || exit 1
bash mutA.sh > mutA.out 2>&1
bash mutB.sh > mutB.out 2>&1
SLIP_MUT_A=1 T=mutA MODES=engine bash tw.sh slip-mutAB > twA.out 2>&1
SLIP_MUT_B=1 T=mutB MODES=engine bash tw.sh slip-mutAB > twB.out 2>&1
SLIP_MUT_A=1 SLIP_MUT_B=1 T=mutAB MODES=engine bash tw.sh slip-mutAB > twAB.out 2>&1
echo finished
