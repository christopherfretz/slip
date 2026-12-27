. $ENV_FILE; cd $BUILD/702-scratch; export SLIP=$BUILD/702-scratch/${1:-slip-base}
run(){ n=$1; shift; for m in $MODES; do V=$VV python3 run1.py o/tw-$T-$n-$STD-$m $STD $m tw/$n "$@"; done; }
P6=(); for i in $(seq 0 5); do P6+=("stay legacy::Arg$i"); done; P40=(); for i in $(seq 0 39); do P40+=("stay legacy::Arg$i"); done
MODES=${MODES:-engine ladders}; T=${T:-base}
for STD in ${STDS:-c++17 c++20 c++23}; do
run better-stays 'stay legacy::Arg' 'stay legacy::take(const legacy::Arg &)'
for n in hidden-friend dependent dependent-one operator friend-of-stayer both range-for macro-readonly swap-two-step stream customization; do run $n 'stay legacy::Arg'; done
run dest-better 'stay legacy::Arg' 'stay legacy::Base'; run macro-two 'stay legacy::Arg'; run macro-friend 'stay legacy::Arg' 'stay legacy::Own' 'stay legacy::Base'
if [ -n "$MORE" ]; then
run stay-changes 'stay legacy::Arg'
for k in 6 6-files; do run many-$k $(:) "${P6[@]}"; done; run many-40 "${P40[@]}"
fi
done
