# A namespace qualifier after `.` or `->` that the instantiation looks up again

Five programs, C++20. Rule: namespace `legacy` moves to `acme`, the file is owned, nothing is read-only.
Main is daaebf90b6 (Kiln pin 69eb598d4f). Values: clang 19, clang 22, g++ 13, g++ 14.

| Program | before | published by the engine and with ladders | ordinary mode |
|---|---|---|---|
| `member_specialized.cpp` | 50 50 4 4 | 4 4 4 4 (wrong with clang) | nothing |
| `member_specialized_reverse.cpp` | 4 4 4 4 | 50 50 4 4 (wrong with clang) | nothing |
| `hidden_by_dominance.cpp` | 50 50 4 4 | 4 4 4 4 (wrong with clang) | nothing |
| `hidden_by_dominance_reverse.cpp` | 4 4 4 4 | 50 50 4 4 (wrong with clang) | nothing |
| `pointer_to_the_current_instantiation.cpp` | 50 50 4 4 | 4 4 4 4 (wrong with clang) | the same image; `slip verify` says `verified` |

In the first four the front end writes `def-only=templated-class,base=no` for the qualifier, and no row for the
instantiation. `proposable()` in `crates/slip_refactor/src/relocate/requalify/rows.rs` offers the new spelling for that
row. With that arm off none of the four wrong images is published. In the fifth the qualifier has a plain `routes=ord`
row, so that arm plays no part.

Modes: engine `--judged-control --judge-rounds 40`; ladders `--site-ladders --judge-rounds 20`; ordinary without either;
all with `--closed-world`.
