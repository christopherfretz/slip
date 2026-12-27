#!/bin/bash
# build the temporary probe tests once, then run them on the kept reports and end to end
. $ENV_FILE; export CARGO_TARGET_DIR=$BUILD/target/562 RUST_TEST_THREADS=6; cd $BUILD/wt/562; S=$BUILD/tmp/562-blake
env -u KILN_LLVM_DIR bash $BUILD/heavy.sh cargo test -p xtask --test corpus_migrate --no-run > $S$BUILD.txt 2>&1 || { echo "build failed"; tail -40 $S$BUILD.txt; exit 1; }
T=$(grep -o '(/[^)]*corpus_migrate-[0-9a-f]*)\|(target[^)]*corpus_migrate-[0-9a-f]*)' $S$BUILD.txt | tr -d '()' | tail -1); echo "test binary $T"
cd xtask
r() { env -u KILN_LLVM_DIR "$T" --exact --nocapture "$@"; }
PROBE_REPORT=$S/pubf/rep.json PROBE_SUMMARY=$BUILD/job76/real/w-Bpub/s.json r unedited::zz_probe_kept_report > $S/kept-pub.txt 2>&1
PROBE_REPORT=$S/repall.json PROBE_SUMMARY=$BUILD/job76/real/w-C4/s.json r unedited::zz_probe_kept_report > $S/kept-c4.txt 2>&1
B=lib/Support/BLAKE3
export PROBE_FILES="include/llvm-c/blake3.h include/llvm/Support/Compiler.h $B/blake3.c $B/blake3_dispatch.c $B/blake3_impl.h $B/blake3_neon.c $B/blake3_portable.c $B/llvm_blake3_prefix.h" PROBE_BUILD_FILES="llvm/Config/llvm-config.h"
for s in $BUILD/target/562/debug/slip $BUILD/bin76/slip-c4b $BUILD/bin76/slip-pub-rel; do
  PROBE_SLIP=$s r unedited::zz_probe_real_c_files > $S/e2e-$(basename $s).txt 2>&1
done
echo done
