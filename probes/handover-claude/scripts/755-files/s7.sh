cd $BUILD/755-scratch
until grep -q "^755-S6-both-UPPER-BOUND exit" t.done; do sleep 2; done; sleep 4
cd $BUILD/wt/755k && git switch -q --detach e0c801eed1 && [ "$(git rev-parse --short=10 HEAD)" = e0c801eed1 ] || { echo "S7 switch failed" >> $BUILD/755-scratch/t.done; exit 1; }
cd $BUILD/755-scratch; (setsid bash ./limit.sh 755-S7-head-third-way 755k >/dev/null 2>&1 &)
bash ./sl755.sh 755k 755-S7-head-third-way
