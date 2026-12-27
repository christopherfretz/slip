cd "$(dirname "$0")"; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO
for f in partial-parameter-after-failure partial-parameter-before-failure; do for l in 19 22; do for k in old b0 b1 trial; do K=$BUILD/802-scratch/bin/$k/kiln++; [ $k = trial ] && K=$BUILD/target/802t/release/kiln++
echo "== $f level $l $k"; $K -x c++ -std=c++20 -fclang-compat=$l -w -fsyntax-only -fkiln-written-refs -fkiln-written-ref-keys -fkiln-dump-written-refs $f.cpp 2>&1 | grep -E 'error|key=partial.*(cert=|skipped-at|fail=)'; done; done; done
