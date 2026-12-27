. $ENV_FILE; cd $BUILD/702-scratch; export SLIP=$BUILD/702-scratch/slip-proto NOVAL=1
S=$NOTES/703-files/stay/programs; P=dump/probes/dependency-keeps-the-root/programs
for p in $P/trait-not-viable-account $S/two-headers $S/unread-class $P/trial-leaves-a-value $P/attempt-leaves-a-value; do echo "=== $(basename $p)"; python3 run1.py o/p-$(basename $p) c++20 engine $p; grep -A40 PROTO o/p-$(basename $p)/run.out; done
export FROM=llvm::sys TO=llvm::msys
for n in hash_template eq_base lt_conv std_swap class_moves w_independent; do
case $n in std_swap) Q="stay llvm::sys::std_swap::Arg";; class_moves) Q="stay llvm::sys::class_moves::operator==";; *) Q=;; esac
echo "=== $n"; python3 run1.py o/p-$n c++20 engine six/$n ${Q:+"$Q"}; grep -E "PROTO|^   " o/p-$n/run.out; done
