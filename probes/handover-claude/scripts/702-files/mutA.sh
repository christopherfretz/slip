. $ENV_FILE; cd $BUILD/702-scratch; export SLIP=$BUILD/702-scratch/slip-mutAB SLIP_MUT_A=1; A=dump/probes/adl-only-in-macro-body
for p in direct src own-file; do for std in c++17 c++20 c++23; do for m in engine ladders; do
V=$([ $std = c++20 ] && echo 1) python3 run1.py o/mA-$p-$std-$m $std $m $A/$p 'stay legacy::Arg'; done; done; cat o/mA-$p-c++20-engine/p; done
