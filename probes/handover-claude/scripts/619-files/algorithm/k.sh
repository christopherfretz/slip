. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/619t/kilnpp; cd $BUILD/wt/619t/kiln
nice -n 10 env -u KILN_LLVM_DIR bash $BUILD/heavy.sh cargo build --release -p kiln_driver > $BUILD/619-scratch/w571/od/k.log 2>&1; echo k $?; tail -3 $BUILD/619-scratch/w571/od/k.log; ls -la $CARGO_TARGET_DIR/release/kiln*
git checkout -q crates/kiln_driver/src/syntax_cmd.rs
cd $BUILD/619-scratch/w571/od; for l in 19 22; do echo "== level $l, dump without the self-check"; $CARGO_TARGET_DIR/release/kiln++ -std=c++20 -fclang-compat=$l -fkiln-written-ref-keys -fkiln-dump-written-refs -fkiln-dump-written-ref-spellings -fsyntax-only k1.cpp 2>&1 | grep spelling; done
