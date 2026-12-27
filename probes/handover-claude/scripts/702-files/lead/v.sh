S=$BUILD/702-scratch/slip-b4; export SLIP_HARNESS=1; T=$NOTES/702-files/tcase
for n in wp636-difference wp636-difference-last wp636-two-twin; do for std in 17 23; do
d=$BUILD/scratch/v702/$n.$std; find $d -mindepth 1 -delete 2>/dev/null; mkdir -p $d; cp -r $T/$n/src $d/own; rm -f $d/own/compile_commands.json; cp $T/$n/policy $d/pol; cd $d
python3 - $std <<'P'
import json,os,sys
d=os.getcwd()+'/own'; json.dump([dict(directory=d,file=f,arguments=['clang++-19','-std=c++'+sys.argv[1],'-I'+d,'-c',f]) for f in sorted(os.listdir(d)) if f.endswith('.cpp')],open('cdb.json','w'))
P
$S migrate run --closed-world --from legacy --to acme --judged-control --judge-rounds 40 -j 2 --policy pol --db cdb.json --owned own --readonly own/dep --store st --summary q --declared decl --relative-to $d --patch p > run.out 2>&1; echo "== $n $std run rc $? patch $(wc -c < p) $(python3 -c "import json;q=json.load(open('q'));print(q['stop_reason'],q['plan'][:12])")"
ov=$(python3 -c "import json;print(json.load(open('q'))['overlay'])"); own=$(python3 -c "import json;print(json.load(open('q'))['plan'])")
for w in "" --closed-world; do pl=$($S plan $w --db cdb.json --store st 2>&1 | grep -oE '[0-9a-f]{64}' | head -1); $S parse --plan $pl --store st --owned own -j 2 > parse.out 2>&1; echo "  own plan [$w]: $($S verify --round 1 -j 2 --plan $pl --overlay $ov --store st --declared decl 2>&1 | grep -E '^(verdict|closed_world|outcome_verdict|agreement|stale|observer mismatch|mismatch verified|  moved)|rror' | tr '\n' ';' | cut -c1-520)"; done
echo "  THE RUN'S plan: $($S verify --round 1 -j 2 --plan $own --overlay $ov --store st --declared decl 2>&1 | grep -E '^(verdict|closed_world|outcome_verdict|agreement|stale|observer mismatch|mismatch verified|  moved)|rror' | tr '\n' ';' | cut -c1-520)"
done; done
