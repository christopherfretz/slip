# ff.sh <run dir of main> <db> <out> <j> [owned/readonly args]: MAIN's final image, judged by the PORT's binary, one verify per reader of <db> whose file matches $PAT (default all); then ff.py splits by the FindFirstPrinter form. $CW: --closed-world if the run had it
. $ENV_FILE; r=$1 db=$2 o=$3 j=$4; shift 4; k=(); while [ $# -gt 1 ]; do [ "$1" = --unobserved ] || k+=("$1" "$2"); shift 2; done; set -- "${k[@]}"; H=$BUILD/802-scratch/ends; [ -e $o ] && { echo "$o exists"; exit 1; }; mkdir -p $o/one
unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1; S=${SLIP:-$BUILD/802-scratch/bin/slip-802trial}; V=$(ls -d $r/declared.decl $r/d 2>/dev/null | head -1); Y=$(ls -d $r/summary.json $r/s.json 2>/dev/null | head -1); T=$(ls -d $r/store $r/st 2>/dev/null | head -1)
python3 - $db $o/db.json "${PAT:-.}" <<'P'
import json,re,sys
d=[e for e in json.load(open(sys.argv[1])) if re.search(sys.argv[3],e['file'])]; json.dump(d,open(sys.argv[2],'w')); print('commands',len(d))
P
ov=$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['overlay'])" $Y); b=$SECONDS
$S plan $CW --db $o/db.json --store $o/store -j $j > $o/plan.log 2>&1; plan=$(grep -oE '[0-9a-f]{64}' $o/plan.log | head -1)
$S parse --plan $plan --store $o/store "$@" -j $j > $o/parse.log 2>&1; echo "parse rc $? $((SECONDS-b))s $(date +%T)"
mkdir -p $o/store/overlays $o/store/blobs; cp $T/overlays/$ov* $o/store/overlays/; find -L $T/blobs -type f -exec cp -n -t $o/store/blobs {} +
find $o/store/shards/$plan/map.0 -type f | grep -oE '[0-9a-f]{64}(\.shard)?$' | cut -c1-64 | sort -u > $o/open.txt
echo "readers: $(grep -c . $o/open.txt)"
for ((i=0;i<j;i++)); do cp -al $o/store $o/s$i; rm -f $o/s$i/lock; done # a store takes one process at a time
export S V ov plan o; xargs --process-slot-var=SLOT -P $j -I{} bash -c 'echo {} > $o/one/{}.sel; $S verify --harness-selection $o/one/{}.sel --plan $plan --store $o/s$SLOT --declared $V --overlay $ov --findings 100000 --locate 100000 --round 1 --report $o/one/{}.json -j 1 > $o/one/{}.log 2>&1' < $o/open.txt
grep -l "store is busy" $o/one/*.log 2>/dev/null | wc -l | sed "s/^/busy stores: /"
echo "verified one by one $((SECONDS-b))s $(date +%T); reports $(find $o/one -name '*.json' | wc -l)"
python3 $H/ff.py $o ${MAINCOLS:-}
