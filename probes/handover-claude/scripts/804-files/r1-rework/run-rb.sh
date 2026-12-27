. $BUILD/765-scratch/arm/env-r.sh
export PATH=$BUILD/765-scratch/arm/clang/bin:$BUILD/765-scratch/arm/gcc/bin:$PATH
L=/usr/aarch64-linux-gnu/lib; o=$BUILD/765-scratch/arm/run-a64b.out
cd $BUILD/wt/713r/crates/slip_cli; { git rev-parse HEAD; file -L $BUILD/765-scratch/arm/target/aarch64-unknown-linux-gnu/debug/deps/slip_cli-ef265b7799808beb | cut -c1-200; } > $o
nice -n 10 bash $BUILD/heavy-first.sh /usr/bin/qemu-aarch64 $L/ld-linux-aarch64.so.1 --library-path $L $BUILD/765-scratch/arm/target/aarch64-unknown-linux-gnu/debug/deps/slip_cli-ef265b7799808beb emitted:: --test-threads 4 >> $o 2>&1; echo "A64B rc $?" >> $o
