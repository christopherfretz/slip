cd $BUILD/613-scratch/gccrun
for std in c++17 c++20 c++23; do p="req_bound req_var sfi_bound sfi_var ctl"; [ $std = c++17 ] && p="sfi_bound sfi_var ctl"
STD=$std python3 run.py ord-$std $BUILD/target/main/release/slip -- $p
STD=$std python3 run.py lad-$std $BUILD/target/main/release/slip --site-ladders --judge-rounds 20 -- $p
STD=$std python3 run.py jud-$std $BUILD/target/584n/release/slip --judged-control --judge-rounds 40 -- $p
done; echo ALLDONE
