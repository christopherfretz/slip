cd $BUILD/lead710; export SLIP_HARNESS=1; unset MAKEFLAGS JOBSERVER_FIFO
i=0; for m in "--judged-control --judge-rounds 40" "--site-ladders --judge-rounds 20" ""; do for o in "--only a/" ""; do for w in "" "--open-world"; do i=$((i+1))
echo "== mode[$m] sel[$o] world[$w]"
$BUILD/target/710/release/slip migrate run --db cdb.json --from legacy --to acme --owned src/a $o $w --store st$i -j 2 --patch p$i --summary q$i --relative-to $BUILD/lead710/src $m > o$i 2>&1; echo "rc $?"; grep -vE '^$' o$i | cut -c1-260 | tail -8; python3 -c "
import json;s=json.load(open('q$i'));print({k:s.get(k) for k in('closed_world','world','stop_reason','judge_rounds')},len(s['units']))"; wc -c < p$i; done; done; done
