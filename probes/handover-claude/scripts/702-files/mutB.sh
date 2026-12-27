. $ENV_FILE; cd $BUILD/702-scratch; export SLIP=$BUILD/702-scratch/slip-mutAB SLIP_MUT_B=1
S=$NOTES/703-files/stay/programs; P=dump/probes/dependency-keeps-the-root/programs
for std in c++17 c++20 c++23; do
for p in $P/trait-not-viable-account $P/trait-not-viable-default $P/trait-not-viable-duration $S/two-headers $S/two-files $S/unread-class $S/one-block; do b=$(basename $p); echo "=== $b"; python3 run1.py o/mB-$b-$std $std engine $p; grep "PROTO apart" o/mB-$b-$std/run.out; done; done
export FROM=llvm::sys TO=llvm::msys
for std in c++17 c++20 c++23; do for n in hash_template eq_base lt_conv std_swap class_moves w_independent; do
case $n in std_swap) Q="stay llvm::sys::std_swap::Arg";; class_moves) Q="stay llvm::sys::class_moves::operator==";; *) Q=;; esac
echo "=== $n"; python3 run1.py o/mB-$n-$std $std engine six/$n ${Q:+"$Q"}; grep "PROTO apart" o/mB-$n-$std/run.out; done; done
