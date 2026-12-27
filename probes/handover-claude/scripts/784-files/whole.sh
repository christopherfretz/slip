. $ENV_FILE; cd $BUILD/wt/784t; export CARGO_TARGET_DIR=$BUILD/target/784t
for m in none U E; do SLIP_MUT=$m bash $BUILD/heavy.sh cargo test -p slip_cli --test verify -- --nocapture --test-threads 1 --exact wp218_fr2_ranges_cxx23_libcxx_verifies > $BUILD/784r/whole-$m.log 2>&1; echo "whole-$m rc $? $(date +%T)" >> $BUILD/784r/done; done
