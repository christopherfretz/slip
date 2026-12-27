# three.sh <slip> <label>: the three readers refused in run A, alone, by hand: parse, then verify against the written-out second image with the run's own declaration
. $ENV_FILE; export SLIP_HARNESS=1; cd $BUILD/755-scratch/toole; S=$1 l=$2 R=$BUILD/corpus13gp/llvm I=$BUILD/755-scratch/cmpclos/image2; mkdir -p st-$l
python3 -c "
import json
json.dump([e for e in json.load(open('../db13gp-closure-all.json')) if e['file'].endswith(('Support/CommandLineTest.cpp','TableGen/IntrinsicEmitter.cpp','MicrosoftDemangleNodes.cpp'))],open('three.json','w'))"
mapfile -t O < <(python3 -c "
import sys
L=open('../r13/755-C-closure-gnu23-w22-p/sides.txt').read().split('\n')
for a,b in zip(L[::2],L[1::2]):
    if a in('--owned','--readonly','--rebuilt'): print(a); print(b)")
$S parse --db three.json "${O[@]}" --store st-$l -j 4 > parse-$l.log 2>&1; P=$(sed -n 's/^plan \([0-9a-f]*\).*/\1/p' parse-$l.log | head -1)
$S verify --plan $P --declared ../r13/755-C-closure-gnu23-w22-p/store/declared/*.decl --root $R/src --post $I/src --root $R$BUILD --post $I$BUILD --store st-$l -j 4 --findings 6000 --report rep-$l.json > ver-$l.log 2>&1; echo "three $l verify rc $? $(date +%T)" >> ../t.done
