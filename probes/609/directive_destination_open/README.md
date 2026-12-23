# A missing `using namespace ::acme;` when the destination namespace is already declared

`slip migrate run --from legacy --to acme --policy policy` (`stay legacy::s`), one file. The operator that moves was found through
`using namespace legacy;`. Before: 7 with g++ 14 and clang++ 19, C++20 and C++23. Command name `clang++-19` (compatibility level 19).

| program | main ed4c90c1aa, ordinary and `--site-ladders` | judged engine (04f35af914): ordinary | judged engine: ladders and `--judged-control` |
|---|---|---|---|
| `src` (`namespace acme { struct Z; }` on the first line) | published, **50** | published, **50** | nothing published |
| `twin` (without that line) | published, 7 | published, 7 | published, 7 |

The images differ in one line: in `twin` Slip writes `using namespace ::acme;` after `using namespace legacy;`, in `src` it does not.
Both compilers and both standards give the same values. The change of the defaulted comparison is a derived change; the publication gate
of WP-609 refuses the image of `src`, which stops the wrong value and loses the move. The missing directive itself has no fix yet.
