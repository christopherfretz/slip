. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/579 RUST_TEST_THREADS=6; cd $BUILD/wt/579
P=$BUILD/target/579/p579/mut; mkdir -p $P
cp crates/slip_refactor/src/relocate/requalify/spell.rs $P/spell.committed.rs
python3 $BUILD/target/579/p579/merged/mut.py || exit 1
bash $BUILD/heavy.sh cargo test -p slip_cli --bin slip --test migrate_run -p slip_refactor --lib --no-run > $P/mb.txt 2>&1; rc=$?
cp $P/spell.committed.rs crates/slip_refactor/src/relocate/requalify/spell.rs
[ $rc = 0 ] || { echo BUILD_FAIL; grep -A8 "^error" $P/mb.txt; exit 1; }
grep Executable $P/mb.txt
E2E=$(grep -o '$BUILD/target[^)]*migrate_run-[0-9a-f]*' $P/mb.txt); U=$(grep -o '$BUILD/target[^)]*slip_refactor-[0-9a-f]*' $P/mb.txt)
for m in 0 1 2 3 4 5 6 7 8 9 10 11 12 13; do
  (cd crates/slip_refactor; ZZ_MUT=$m $U declaring_tests > $P/mu-$m.txt 2>&1; echo "== $m unit rc=$?"; grep "FAILED$" $P/mu-$m.txt)
  (cd crates/slip_cli; ZZ_MUT=$m $E2E wp579 > $P/me-$m.txt 2>&1; echo "== $m e2e rc=$?"; grep "FAILED$\|test result" $P/me-$m.txt)
done
echo MUT_DONE
