. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/785; cd $BUILD/wt/785
until grep -q "^D " $BUILD/785-scratch/n2.log; do sleep 3; done
bash $BUILD/heavy.sh cargo test -p slip_model -p slip_digest -p slip_verify --no-fail-fast -- --test-threads 4; echo R units $?
bash $BUILD/heavy.sh cargo test -p slip_cli --test verify --test verify_wrong_images --no-fail-fast -- --test-threads 4; echo R verify $?
bash $BUILD/heavy.sh cargo test -p slip_cli --test migrate_run --no-fail-fast -- --test-threads 6 block_scope wp394 wp636 defaulted_comparison wp609_gate wp630 known_lost_moves wp584_ wp611_ wp785; echo R migrate $?
