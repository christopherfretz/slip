# s8.sh <full sha>: S8 = S7's commit + the name inventory (throwaway), same slice, opening and limit; never beside S7
cd $BUILD/755-scratch; C=$1; L=755-S8-name-inventory
until grep -q "^755-S7-head-third-way exit" t.done; do sleep 2; done; sleep 4
git -C $BUILD/wt/755k merge-base --is-ancestor e0c801eed1 $C && [ -z "$(git -C $BUILD/wt/755k diff --name-only e0c801eed1 $C -- kiln)" ] && cmp -s cdb/with.json $BUILD/corpus755/llvm$BUILD/compile_commands.json || { echo "S8 refused: base, pin or opening" >> t.done; exit 1; }
git -C $BUILD/wt/755k switch -q --detach $C && [ "$(git -C $BUILD/wt/755k rev-parse HEAD)" = "$C" ] || { echo "S8 switch failed" >> t.done; exit 1; }
(setsid bash ./limit.sh $L 755k >/dev/null 2>&1 &)
bash ./sl755.sh 755k $L
