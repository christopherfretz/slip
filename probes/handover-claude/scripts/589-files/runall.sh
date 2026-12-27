cd $BUILD/589-probe
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/589-main RUST_TEST_THREADS=6
D=$BUILD/target/589-main/debug/deps
(cd $BUILD/wt/589-main && bash $BUILD/heavy.sh cargo test --no-run -p slip_refactor -p slip_cli --test relocate_survey --test verify_wrong_images --test relocate_render_verify) > $BUILD/results/589-m-build2.txt 2>&1
bin(){ grep -ho "$D/$1-[0-9a-f]*" $BUILD/results/589-m-build.txt $BUILD/results/589-m-build2.txt | tail -1; }
W=$BUILD/wt/589-main/crates
t(){ m=$1; c=$2; b=$3; shift 3; echo "-- $b $*"; (cd $W/$c; ZZ_MUT="$m" $(bin $b) "$@" 2>&1 | grep -E "^test .*FAILED|^test result" | sed 's/finished.*//'); }
for m in equal pieces stance file le_lo le_hi always err no_note no_counter; do echo "== $m"; t $m slip_refactor slip_refactor wp589; done
for m in "" nopair any keep_only none_only; do echo "== $m"; t "$m" slip_refactor slip_refactor wp589; t "$m" slip_refactor relocate_survey wp439 wp305 wp351 wp361; t "$m" slip_cli verify_wrong_images wp439 wp305; t "$m" slip_cli relocate_render_verify wp439 wp305; [ -n "$m" ] && t $m slip_cli migrate_run wp589; done
for m in err always equal; do echo "== $m (migrate_run)"; t $m slip_cli migrate_run wp589; done
echo ALLDONE
