# checks, then the 14+10 changed tests, then the whole migrate_run binary
S=$BUILD/702-scratch; . $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/702; cd $BUILD/wt/702
bash $BUILD/checks.sh $S/checks.log; r=$?; grep "^error\| rc \|violation" -A5 $S/checks.log | cut -c1-200 | head -60; [ $r = 0 ] || exit 1
bash $BUILD/heavy.sh cargo test -p slip_cli --test migrate_run --no-run > $S/tb-cli.log 2>&1 || { grep -E "^error" -A8 $S/tb-cli.log; exit 1; }
b=$(sed -n 's/.*Executable tests.*(\(.*\))/\1/p' $S/tb-cli.log); cp $b $S/mrfull
TT=16 bash $S/mr.sh $S/mrfull $S/mr-touched.log wp584 wp610 wp702 wp636 > /dev/null; grep "FAILED\|^test res" $S/mr-touched.log; grep -A7 "panicked at" $S/mr-touched.log | cut -c1-500
grep -q "^test result: ok" $S/mr-touched.log || exit 1
TT=16 bash $S/mr.sh $S/mrfull $S/mr-full.log > /dev/null; grep "FAILED\|^test res" $S/mr-full.log
