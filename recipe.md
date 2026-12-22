# C++20 / C++23 corpus: recipe for any host (clang++-19, libstdc++ 14, cmake, make, a checkout of main)
One checkout, one corpus root and one cargo target dir PER STANDARD. ROOT = an empty directory on a large local disk;
FILES = the directory (absolute) with this recipe, cxx23-llvm19.patch and trim-generate.py.

    S=20                                   # or 23
    git clone --recurse-submodules https://github.com/christopherfretz/slip $ROOT/slip-cxx$S   # or a git worktree + submodule update --init kiln
    cd $ROOT/slip-cxx$S                    # engine mode: git checkout <engine branch sha>; git submodule update --init kiln
    sed -i "s/^cxx_std = 17$/cxx_std = $S/" bench/corpora.toml      # the only switch: database, judge build and baseline build all read it
    python3 -I $FILES/trim-generate.py .   # 8 of the 53 generate targets: required at 23, saves time at 20 (see below)
    export SLIP_CORPUS_DIR=$ROOT/corpus-cxx$S CARGO_TARGET_DIR=$ROOT/target-cxx$S      # corpus root must be absolute
    # MAKEFLAGS with the host's jobserver FIFO as for the C++17 runs (without one make runs a single job)
    cargo xtask corpus fetch llvm
    [ $S = 23 ] && git -C $SLIP_CORPUS_DIR/llvm/src apply $FILES/cxx23-llvm19.patch   # before configure
    cargo xtask corpus configure llvm
    cargo xtask corpus status llvm         # "4073 entries", "generated done"
    grep -o -- '-std=c++[0-9]*' $SLIP_CORPUS_DIR/llvm/build/compile_commands.json | sort | uniq -c      # exactly: 4044 -std=c++$S
    # ordinary mode
    cargo xtask corpus target run lib-support-slice --keep --verify-timeout 3600
    cargo xtask corpus target run support           --keep --verify-timeout 3600
    # engine mode (branch checkout only; main has no such option)
    cargo xtask corpus target run lib-support-slice --keep --verify-timeout 3600 --judged-control
    cargo xtask corpus target run support           --keep --verify-timeout 3600 --judged-control --judge-rounds 40

- Fetching again can be saved: copy `llvm/src` and `llvm/fetch.stamp` of a clean C++17 corpus into the new root with cp -a.
- Do NOT name the row differently: targets.rs sets the closed world only for the corpus called "llvm".
- Do NOT rewrite the database of a C++17 corpus: no stamp notices it, and the judge and the baseline still build C++17.
- The tracked edit of bench/corpora.toml must stay uncommitted or be a local commit; result and history files do not name the standard: copy
  bench/results/targets/*.json and bench/history/targets/*.jsonl out under a name with the standard after each run.
- Every published C++23 figure names the source patch (three LLVM headers: ScopedPrinter.h and TGParser.h (definitions moved past the types they need), BitstreamRemarkParser.h (one include); clang++-19 needs it).
- Trimmed generate list: at C++23 `llvm-tblgen` does not compile with clang++-19 (GlobalISelMatchTable.h, same cause). It is outside the slice and
  the closure; both need only what `llvm-min-tblgen` makes. The other database entries then lack generated headers, so use a corpus configured this way for
  `lib-support-slice` and `support` only.

Proved on one host at main e05a4ed57: the last configure at C++23 (exit 0, 30 generated files), on a tree where earlier attempts had
already built part; the steps were not repeated from an empty root. Compile (-fsyntax-only) and `slip parse` of all 398 closure units: C++20 all; C++23 386 on
the unpatched source and the other 12 on the patched one, with the generated headers of the C++17 build.
NOT proved: link and SupportTests at 20/23, any `target run` at 20/23, engine mode at 20/23. The first step of `support` is the baseline build and two
test runs, which show the first point; look at that before anything else.
Expected (C++17 figures, none measured at 20/23): fetch 1 min; configure 3 to 5 min; ordinary slice 18 min on a busy 64-core host; engine slice 12 min;
engine closure 1 h 28 min with 62 jobs, of which the baseline is about 11 min; ordinary closure: no figure. Disk: corpus 2.4 GB per standard, store 5 to
10 GB per closure run, about 190,000 files per source copy (the closure makes two) in $CARGO_TARGET_DIR/corpus-targets, kept because of --keep.
