# WP-850: the stand-in on main

The migration `clang` -> `llvm` over the 104 units of LLVM 19.1.7's `BasicTests`, destination full. Tool: Slip `86c209a1ad37` with `SLIP_TRIAL_REACH_HOLDS=1`, front end `3c6aabacdcc8`.
x86_64, clang++ 19.1.7, C++17, clang level 19, libstdc++ 14.2.0-19, closed world, engine. One hand change of the sources: `header.diff`.

Start with `figures.md`, then `top-causes.md`. `aliases.tsv` and `aliases-by-directory.tsv` are step 0, a plain text search for namespace aliases, one line per alias.
