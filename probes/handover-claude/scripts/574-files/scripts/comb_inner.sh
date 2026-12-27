. $ENV_FILE; cd $BUILD/wt/574
export CARGO_TARGET_DIR=$BUILD/target/574
cargo clippy --keep-going --all-targets -- -D warnings; echo "clippy default $?"
cargo clippy --keep-going -p slip_kiln -p slip_digest -p slip_script -p slip_refactor -p slip_cli --all-targets -- -D warnings; echo "clippy kiln $?"
cargo test -p slip_model -p slip_reduce -p slip_refactor -p slip_verify -p slip_digest -p slip_cli -p xtask --no-run > /tmp/b11.log 2>&1; echo "clean test build $?"
rm -rf /tmp/pre574; mkdir -p /tmp/pre574
F="crates/slip_reduce/src/fold.rs crates/slip_reduce/src/survey.rs crates/slip_cli/src/migrate_run.rs crates/slip_cli/src/migrate_run/publication.rs crates/slip_cli/src/migrate_run/judge.rs crates/slip_cli/src/migrate_run/sweep.rs crates/slip_cli/src/migrate_run/sweep/ledger.rs crates/slip_cli/src/migrate_run/sweep/evidence.rs xtask/src/corpus/no_verdict.rs xtask/src/corpus/migrate.rs"
cp -p --parents $F /tmp/pre574/
python3 $BUILD/briefs/574-probes/mut_stage2.py $PWD
export CARGO_TARGET_DIR=$BUILD/target/574m
cargo test -p slip_refactor --test relocate_render --test relocate_survey --test relocate_refusals --no-run && cargo test -p slip_cli --bins --lib --test migrate_run --no-run && cargo test -p xtask --test corpus_migrate --lib --no-run; echo "mutant build $?"
cp -p -r /tmp/pre574/. ./
git status --short
