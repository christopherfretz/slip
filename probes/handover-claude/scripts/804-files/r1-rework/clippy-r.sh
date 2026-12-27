. $BUILD/765-scratch/arm/env-r.sh
o=$BUILD/765-scratch/arm/clippy-r.out
k=$(sed -n 's/^head .* crates //p' $BUILD/765-scratch/checks-804b.log)
{ echo "head $(git rev-parse HEAD) dirty $(git status --porcelain -uno | wc -l) target $CARGO_BUILD_TARGET crates $k"
bash $BUILD/heavy-first.sh cargo clippy --all-targets -- -D warnings; echo "A64 clippy default rc $?"
bash $BUILD/heavy-first.sh cargo clippy $k --all-targets -- -D warnings; echo "A64 clippy kiln rc $?"; } > $o 2>&1
