cd $NOTES/802-files/candidates
for f in macro-class-partial macro-class-partial-without-macro; do for l in 19 22; do for k in b0 b1; do echo "== $f level $l $k"; $BUILD/802-scratch/bin/$k/kiln++ -x c++ -std=c++20 -fclang-compat=$l -w -fsyntax-only -fkiln-written-refs -fkiln-written-ref-keys -fkiln-dump-written-refs $f.cpp 2>&1 | grep -E 'error|key=partial.*(cert=|skipped-at)'; done; done; done
