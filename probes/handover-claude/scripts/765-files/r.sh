# r.sh <slip> <std> <label>
here=$BUILD/scratch/t765b
val(){ for c in clang++-19 g++-13 g++-14; do $c -std=$1 -I. own/a.cpp -o x 2>/dev/null && { ./x; echo -n "$? "; } || echo -n "error "; done; }
for m in "--judged-control --judge-rounds 40" "--site-ladders --judge-rounds 20" ""; do d=$(mktemp -d); cp -r $here/own $here/dep $d; cd $d; b=$(val $2)
printf '[{"directory":"%s","file":"%s/own/a.cpp","arguments":["clang++-19","-std=%s","-I%s","-c","%s/own/a.cpp"]}]' $d $d $2 $d $d > cdb.json
SLIP_HARNESS=1 $1 migrate run --db cdb.json --from legacy --to acme --owned own --readonly dep --closed-world --store st -j 2 --patch p --summary q --relative-to $d $m > log 2>&1
e=$(python3 -c 'import json;print(json.load(open("q"))["stop_reason"])'); a="nothing published"; [ -s p ] && { patch -s -p0 -i p; a="published $(val $2)"; }; echo "$3 $2 [${m:-ordinary}] before $b| $e: $a"; done
