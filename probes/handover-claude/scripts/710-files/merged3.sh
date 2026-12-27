# checks, then the tests that the second merge can touch; logs m3/*.log
cd $BUILD/wt/710; . $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/710 RUST_TEST_THREADS=4; S=$BUILD/710-scratch/m3; mkdir -p $S
[ -z "$(git status --porcelain)" ] || { echo DIRTY; exit 1; }; echo "HEAD $(git rev-parse HEAD) $(date +%T)"
nice -n 10 bash $BUILD/checks.sh $S/checks.log; echo "$(date +%T) $(tail -1 $S/checks.log)"
t() { l=$S/$1.log; shift; nice -n 10 bash $BUILD/heavy.sh cargo test --no-fail-fast "$@" > $l 2>&1; echo "ENDED rc $?" >> $l
  echo "$(basename $l) $(date +%T) $(tail -1 $l) pass $(grep '^test result' $l | awk '{p+=$4;f+=$6}END{print p" fail "f}')"; grep "^test .*FAILED\|^error" $l; }
t tables -p slip_digest --test tables
t mig -p slip_cli --test migrate_run -- failed_lookup:: friend_first:: refused_openings:: wp584_compilers:: wp631_friend:: derived_rows:: wp476_passes:: wp734_
t vf -p slip_cli --test verify -- failed_lookup:: wp734_
echo "done $(date +%T)"
