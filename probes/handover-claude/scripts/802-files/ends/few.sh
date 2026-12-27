# few.sh <list of readers> <out> <j>: judges only these readers with the port's binary, on main's image of ff (own store clones); ff's own flags
. $ENV_FILE; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1; H=$BUILD/802-scratch/ends; o=$2 j=$3; mkdir -p $o/one; S=$BUILD/802-scratch/bin/slip-802trial
plan=$(grep -oE '[0-9a-f]{64}' $H/ff/plan.log | head -1); ov=$(basename $(ls $H/ff/store/overlays/*.ovly) .ovly); V=$H/m4/declared.decl
for ((i=0;i<j;i++)); do cp -al $H/ff/store $o/s$i; rm -f $o/s$i/lock; done
export S V ov plan o; xargs --process-slot-var=SLOT -P $j -I{} bash -c 'echo {} > $o/one/{}.sel; $S verify --harness-selection $o/one/{}.sel --plan $plan --store $o/s$SLOT --declared $V --overlay $ov --findings 100000 --locate 100000 --round 1 --report $o/one/{}.json -j 1 > $o/one/{}.log 2>&1' < $1
echo done
