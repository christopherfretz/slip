. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/702; cd $BUILD/wt/702
if bash $BUILD/heavy.sh cargo build --release -p slip_cli --bin slip > $BUILD/702-scratch/$1.build 2>&1; then cp $BUILD/target/702/release/slip $BUILD/702-scratch/$1; echo built; else grep -E "^error" -A14 $BUILD/702-scratch/$1.build | head -80; echo FAILED; fi
