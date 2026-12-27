#!/bin/bash
# waits for the first batch, then a green baseline, then the four again
while ! grep -q "^DONE\|^drain\|Error" $BUILD/622-scratch/mut2.out; do sleep 5; done
bash $BUILD/622-scratch/run.sh $BUILD/622-scratch/base-verify.log test --no-fail-fast -p slip_cli --test verify -- wp622
grep -q "^END 0" $BUILD/622-scratch/base-verify.log || { echo "BASE RED" > $BUILD/622-scratch/mut2b.out; exit 1; }
mkdir -p $BUILD/622-scratch/mut2-invalid
for n in friend-in-c_homes friend-in-unit local-extern-guard holder; do mv $BUILD/622-scratch/mut2/$n-1.log $BUILD/622-scratch/mut2-invalid/; done
python3 $BUILD/622-scratch/mut2.py friend-in-c_homes friend-in-unit local-extern-guard holder > $BUILD/622-scratch/mut2b.out 2>&1
