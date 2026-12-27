cd $BUILD/wt/601
echo "== tests"
cargo test --no-run -p slip_exec -p xtask --test jobserver --test transform_stop --lib 2>&1 | grep -vE "Compiling|Executable"
(unset MAKEFLAGS CARGO_MAKEFLAGS; env -u KILN_LLVM_DIR cargo test --no-fail-fast -p slip_exec 2>&1 | grep -vE "\.\.\. ok$" | tail -80
env -u KILN_LLVM_DIR cargo test --no-fail-fast -p xtask --test jobserver --test transform_stop 2>&1 | grep -vE "\.\.\. ok$" | tail -60)
echo "== clippy"
cargo clippy -p slip_exec -p xtask --all-targets -- -D warnings 2>&1 | grep -vE "Checking|Compiling" | tail -80
echo "== lint"; cargo run -q -p xtask -- lint 2>&1 | tail -30
echo "== mac"; RUSTFLAGS="--sysroot $BUILD/601-scratch/mac/sys" CARGO_TARGET_DIR=$BUILD/target/601/mac cargo check -p slip_exec --target aarch64-apple-darwin 2>&1 | tail -15
echo "== finished"
