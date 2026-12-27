. $BUILD/765-scratch/arm/env-r.sh
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/aarch64-linux-gnu-gcc-14
o=$BUILD/765-scratch/arm/test-r.out
{ echo "head $(git rev-parse HEAD) dirty $(git status --porcelain -uno | wc -l)"
bash $BUILD/heavy-first.sh cargo test -p slip_cli --lib --no-run; echo "A64 build rc $?"; } > $o 2>&1
b=$(sed -n 's/.*Executable.*(\(.*\/slip_cli-[0-9a-f]*\)).*/\1/p' $o | tail -1); [ -n "$b" ] || { echo A64DONE >> $o; exit 1; }
file -L $b >> $o 2>&1
export PATH=$BUILD/765-scratch/arm/clang/bin:$BUILD/765-scratch/arm/gcc/bin:$PATH
cd crates/slip_cli; nice -n 10 bash $BUILD/heavy-first.sh /usr/bin/qemu-aarch64 -L /usr/aarch64-linux-gnu $b emitted:: --test-threads 4 >> $o 2>&1; echo "A64 test rc $?" >> $o; echo A64DONE >> $o
