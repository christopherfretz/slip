# x.sh <run dir of main> <db> <out> <j> <owned/readonly args...>: verifies MAIN's final image with the PORT's binary
. $ENV_FILE; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1; r=$1 db=$2 o=$3 j=$4; shift 4; S=${SLIP:-$BUILD/802-scratch/bin/slip-802trial}
[ -e $o ] && { echo "$o exists"; exit 1; }; mkdir -p $o; V=$(ls -d $r/declared.decl $r/d 2>/dev/null | head -1); Y=$(ls -d $r/summary.json $r/s.json 2>/dev/null | head -1); T=$(ls -d $r/store $r/st 2>/dev/null | head -1)
ov=$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['overlay'])" $Y)
$S parse --db $db --store $o/store "$@" -j $j > $o/parse.log 2>&1; echo "parse rc $?"; plan=$(sed -n 's/^plan //p' $o/parse.log | head -1)
mkdir -p $o/store/overlays $o/store/blobs; cp $T/overlays/$ov* $o/store/overlays/; cp -n $T/blobs/* $o/store/blobs/ 2>/dev/null || find $T/blobs -type f -exec cp -n -t $o/store/blobs {} +
$S verify --plan $plan --store $o/store --declared $V --overlay $ov --findings 100000 --locate 16 --round 1 --report $o/cols.json -j $j > $o/verify.log 2>&1; echo "verify rc $?"
