# WP-850: the stand-in on main

The migration `clang` -> `llvm` over the 104 units of LLVM 19.1.7's `BasicTests`, destination full. Tool: Slip `86c209a1ad37` with `SLIP_TRIAL_REACH_HOLDS=1`, front end `3c6aabacdcc8`.
x86_64, clang++ 19.1.7, C++17, clang level 19, libstdc++ 14.2.0-19, closed world, engine. One hand change of the sources: `header.diff`.

- `aliases.tsv`, `aliases-by-directory.tsv`: step 0, a plain text search (`scripts/aliases.py`), one line per alias.
- The rest is written while the run goes on; `figures.md` is the entry when it exists.
