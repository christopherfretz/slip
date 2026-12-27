# ovl.sh <slip> <label>: the same three with the run's own overlay (it carries the spans the string rule needs)
. $ENV_FILE; export SLIP_HARNESS=1; cd $BUILD/755-scratch/toole; S=$1 l=$2; O=b814f3304c2a6cc8481bdbf21e430207d763f94b47382ecf8757b5b80182c368; Q=../r13/755-C-closure-gnu23-w22-p/store
python3 - $l <<'P'
import json,subprocess,os,shutil,sys
Q='../r13/755-C-closure-gnu23-w22-p/store/'; D=f'st-{sys.argv[1]}/'; os.makedirs(D+'overlays',exist_ok=True); os.makedirs(D+'blobs',exist_ok=True); shutil.copy(Q+'overlays/b814f3304c2a6cc8481bdbf21e430207d763f94b47382ecf8757b5b80182c368.ovly',D+'overlays/')
o=json.loads(subprocess.run(['../slip-c-a893a508f4','dump',Q+'overlays/b814f3304c2a6cc8481bdbf21e430207d763f94b47382ecf8757b5b80182c368.ovly'],capture_output=True).stdout)['sections']['overlay']
for f in o['files']:
    for s in('pre','post'):
        c=f[s]['content']
        if os.path.exists(Q+'blobs/'+c) and not os.path.exists(D+'blobs/'+c): shutil.copy(Q+'blobs/'+c,D+'blobs/')
P
P=$(sed -n 's/^plan \([0-9a-f]*\).*/\1/p' parse-$l.log | head -1)
$S verify --plan $P --round 1 --declared $Q/declared/*.decl --overlay $O --store st-$l -j 4 --findings 6000 --report repo-$l.json > vero-$l.log 2>&1; echo "ovl $l verify rc $? $(date +%T)" >> ../t.done
