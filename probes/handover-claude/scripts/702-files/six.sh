. $ENV_FILE; export SLIP=${SLIP:-$BUILD/702-scratch/slip-base} FROM=llvm::sys TO=llvm::msys; cd $BUILD/702-scratch
T=${T:-base}
one(){ std=$1;n=$2
case $n in std_swap) P="stay llvm::sys::std_swap::Arg"; K=swap;; class_moves) P="stay llvm::sys::class_moves::operator=="; K=Arg;; eq_base) P=; K=operator==;; lt_conv) P=; K="operator<";; hash_template) P=;K=hash_value;; w_independent) P=;K=f;; esac
for m in engine ladders; do
V=$([ $std = c++20 ] && echo 1) python3 run1.py o/$T-$n-$std-$m $std $m six/$n ${P:+"$P"}
python3 run1.py o/$T-$n-$std-$m-cured $std $m six/$n ${P:+"$P"} "stay llvm::sys::$n::$K" | sed 's/^/   CURED /'
done; }
for std in c++20 c++17 c++23; do for n in hash_template eq_base lt_conv std_swap class_moves w_independent; do one $std $n > o/$T-$n-$std.txt 2>&1 & done; wait; done
cat o/$T-*-c++??.txt > six-$T.out; echo done >> six-$T.out
