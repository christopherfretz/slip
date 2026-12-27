# when the 2,471 programs end and none differs from tool C: end run A by SIGTERM (its store stays), then the closure once with tool E
. $ENV_FILE; cd $BUILD/755-scratch; until grep -q "^toolE programs rc" t.done; do sleep 1; done
python3 toole/cmp.py > toole/cmp.txt || { echo "rerun NOT started: programs differ $(date +%T)" >> t.done; exit 1; }
[ "$(readlink /proc/2205540/exe)" = $BUILD/755-scratch/slip-c-a893a508f4 ] && kill -TERM 2205540; while [ -e /proc/2205540 ]; do sleep 1; done
CROOT=$BUILD/corpus13gp exec bash runclos.sh $BUILD/755-scratch/slip-e-1482c6ac5d 755-E-closure-gnu23-w22-p $BUILD/755-scratch/db13gp-closure-all.json
