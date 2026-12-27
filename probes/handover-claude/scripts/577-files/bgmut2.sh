. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/577; cd $BUILD/wt/577
[ -z "$(git status --porcelain -uno)" ] || { echo dirty; exit 1; }
for m in ${*:-M1_movers_pi M2_theta_no_template M3_no_spec_ties M4_no_block_ties M5_not_transitive M6_names_what_stays M7_no_partial M8_every_place M9_instantiations_too M10_movers_name_stayers}; do
  python3 $BUILD/577-scratch/mut.py $m || continue
  L=$BUILD/577-scratch/mut-$m.log
  bash $BUILD/heavy.sh cargo test -p slip_cli --test migrate_run --no-run > $L 2>&1 && bash $BUILD/heavy.sh cargo test -p slip_refactor --test relocate_requalify --no-run >> $L 2>&1
  echo "== $m"; grep "^error" $L
  C=$(ls -t $BUILD/target/577/debug/deps/migrate_run-* | grep -v "\.d$" | head -1); Q=$(ls -t $BUILD/target/577/debug/deps/relocate_requalify-* | grep -v "\.d$" | head -1)
  (cd crates/slip_cli; nice -n 10 $C wp577 --skip wp577_known_limit --test-threads 4 >> $L 2>&1); (cd crates/slip_refactor; nice -n 10 $Q wp577 rq_found rq_members rq_pin --test-threads 4 >> $L 2>&1)
  grep "^test .*FAILED\|^test result\|panicked" $L | cut -c1-200
  git checkout -q -- crates
done
echo mutants done
