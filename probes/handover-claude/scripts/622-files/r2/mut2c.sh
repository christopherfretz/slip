while ! grep -q COSTDONE $BUILD/622-scratch/cost.out; do sleep 3; done
cd $BUILD/wt/622; git diff --quiet || { echo "TREE DIRTY" > $BUILD/622-scratch/mut2c.out; exit 1; }
rm -f $BUILD/622-scratch/base2.log $BUILD/622-scratch/base3.log
bash $BUILD/622-scratch/run.sh $BUILD/622-scratch/base2.log test --no-fail-fast -p slip_digest --lib --test differ --test equal --test indeterminate --test tree_spine
bash $BUILD/622-scratch/run.sh $BUILD/622-scratch/base3.log test --no-fail-fast -p slip_cli --test verify -- wp622
grep -q "^END 0" $BUILD/622-scratch/base2.log && grep -q "^END 0" $BUILD/622-scratch/base3.log || { echo "BASE RED" > $BUILD/622-scratch/mut2c.out; exit 1; }
python3 $BUILD/622-scratch/mut2.py friend-in-c_homes friend-in-unit holder own-local-extern default-index default-home absorb start innermost-only planner-c-linkage > $BUILD/622-scratch/mut2c.out 2>&1
