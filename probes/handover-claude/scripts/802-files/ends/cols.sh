# cols.sh <slip> <dir with store and summary.json> <declared.decl> [j]: verifies the final image of a run once more and prints the four columns
unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1; s=$1 d=$2 decl=$3 j=${4:-8}
read -r plan ov < <(python3 -c "import json,sys;q=json.load(open(sys.argv[1]));print(q['plan'],q['overlay'])" $d/summary.json)
$s parse --plan $plan --store $d/store -j $j > $d/cols-parse.log 2>&1; echo "parse rc $?"
python3 -c "import json,sys;q=json.load(open(sys.argv[1]));print('\\n'.join(u['observer'] for u in q['units'] if u.get('observer')))" $d/summary.json > $d/observers.txt
$s verify --harness-selection $d/observers.txt --plan $plan --store $d/store --declared $decl --overlay $ov --findings 100000 --locate 16 --round 1 --report $d/cols.json -j $j > $d/cols-verify.log 2>&1; echo "verify rc $?"
python3 $BUILD/802-scratch/ends/cols.py $d
