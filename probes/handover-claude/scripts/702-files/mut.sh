S=$BUILD/702-scratch; . $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/702; cd $BUILD/wt/702
bash $BUILD/heavy.sh cargo test -p slip_cli --test migrate_run --no-run > $S/tb-mut.log 2>&1 || { grep -E "^error" -A8 $S/tb-mut.log; exit 1; }
b=$(sed -n 's/.*Executable tests.*(\(.*\))/\1/p' $S/tb-mut.log); cp $b $S/mrmut
for m in none noverdict nofallback nowider postalways onerow no39 forloc overload early ign-finding ign-diagnostic ign-split ign-unverified ign-binding lastapart; do
 F="wp702 wp636 wp584 wp610"; echo "== $m"; SLIP_MUT=$m TT=20 bash $S/mr.sh $S/mrmut $S/mut-$m.log $F > /dev/null
 grep "^test .*FAILED" $S/mut-$m.log | sed 's/^test //;s/ \.\.\. FAILED//' | sort; grep "^test res" $S/mut-$m.log; done
