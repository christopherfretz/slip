# mutrun2.sh [n...]: each mutant of mut2.py in $BUILD/wt/628m: build, then the tests of the rule; results in mut2.txt
cd $BUILD/wt/628m; . $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/628m
R=$BUILD/628-scratch/mut2.txt; T=$CARGO_TARGET_DIR/debug/deps
for n in ${*:-$(python3 $BUILD/628-scratch/mut2.py list | cut -d' ' -f1)}; do
  L=$BUILD/628-scratch/mut2-$n.log
  name=$(python3 $BUILD/628-scratch/mut2.py apply $n) || { echo "$n APPLY FAILED" >> $R; continue; }
  bash $BUILD/heavy.sh cargo test --no-run -p slip_digest --lib -p slip_verify --test relaxed -p slip_cli --test migrate_run > $L 2>&1; rc=$?
  bash $BUILD/heavy.sh cargo test --no-run -p slip_cli --lib >> $L 2>&1; rc=$rc/$?
  if [ $rc = 0/0 ]; then
    for b in $(grep -o "($T/[a-z_]*-[0-9a-f]*)" $L | tr -d '()' | sort -u); do
      case $b in
        */migrate_run-*) (cd crates/slip_cli; nice $b --test-threads 4 wp628 wp474_held_nomination);;
        */slip_digest-*) (cd crates/slip_digest; nice $b changed_);;
        */slip_cli-*) (cd crates/slip_cli; nice $b wp628);;
        */relaxed-*) (cd crates/slip_verify; nice $b --test-threads 4);;
      esac >> $L 2>&1
    done
  fi
  python3 $BUILD/628-scratch/mut2.py revert
  echo "$n $name build=$rc ran=$(grep -c '^test result' $L) failed: $(grep -o '^test .*FAILED' $L | sed 's/^test //;s/ \.\.\. FAILED//;s/.*:://' | tr '\n' ' ')" >> $R
done
echo done >> $R
